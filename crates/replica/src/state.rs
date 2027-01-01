//! What a device remembers of its sync, in SQLite, in the cache folder. It can be deleted at any time: whatever is wrong
//! with it has one answer, to put it aside and read the folder and the log again.
//!
//! The one writer of `<cache>/<folder's id>/sync.sqlite`, and of all its tables: `progress`, `paths`, `sent`.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
    time::Duration,
};

use logic::{lang::tr, path::VaultPath};
use platform::config;
use rusqlite::{Connection, ErrorCode, OpenFlags, Row, Transaction, TransactionBehavior::Immediate, params};
use serde::{Serialize, de::DeserializeOwned};
use sync::{Changes, Saved, doors::State};

/// Each brings the tables from the version of its place to the next. One is added for a change, and none is ever edited:
/// it was applied on the computers of our users.
const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_state.sql")];

/// A program that was just killed may still hold the file for a moment.
const PATIENCE: Duration = Duration::from_secs(3);

/// The state of one vault's folder. Only the program that holds the folder's lock (`setup::open`) writes it: two that
/// synced one folder would each take the other's work for the user's.
pub struct SavedState {
    db: Connection,
    file: PathBuf,
}

impl SavedState {
    /// Where the state of the vault in `folder` goes: beside its index.
    pub fn place(folder: &Path) -> Result<PathBuf, String> {
        let dir = config::cache_dir().join(format!("{:016x}", config::folder_id(folder)));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let real = |path: &Path| fs::canonicalize(path).map_err(|e| e.to_string());
        // Synced itself, it would change with each pass, and make another.
        if real(&dir)?.starts_with(real(folder)?) {
            return Err(tr("the cache folder is inside the vault", "le dossier de cache est dans le coffre").into());
        }
        Ok(dir.join("sync.sqlite"))
    }

    /// Opens it, empty if it is not there, is damaged, or was written by a later version of the program.
    pub fn open(file: &Path) -> Result<SavedState, String> {
        file.parent().map_or(Ok(()), fs::create_dir_all).map_err(|e| e.to_string())?;
        let db = match connect(file) {
            Err(Trouble::Damaged(_)) => renew(file)?,
            db => db.map_err(|e| e.to_string())?,
        };
        Ok(SavedState { db, file: file.to_path_buf() })
    }

    /// What it says now, changing nothing, even while another program syncs. `None` if the folder was never synced.
    pub fn peek(file: &Path) -> Result<Option<Saved>, String> {
        if !file.try_exists().map_err(|e| e.to_string())? {
            return Ok(None);
        }
        let look = || -> Result<Saved, Trouble> {
            let mut db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            db.busy_timeout(PATIENCE)?;
            // One moment for the three tables.
            let now = db.transaction()?;
            read(&now)
        };
        look().map(Some).map_err(|e| e.to_string())
    }

    /// Removes it, and what was put aside: this folder leaves its vault, or joins another. Fine if there is none.
    pub fn forget(file: &Path) -> Result<(), String> {
        config::remove_database(file).map_err(|e| e.to_string())
    }
}

impl State for SavedState {
    fn load(&mut self) -> Result<Saved, String> {
        match read(&self.db) {
            Err(Trouble::Damaged(_)) => {
                // Closed before it is moved.
                self.db = Connection::open_in_memory().map_err(|e| e.to_string())?;
                self.db = renew(&self.file)?;
                Ok(Saved::default())
            }
            saved => saved.map_err(|e| e.to_string()),
        }
    }

    fn save(&mut self, changes: &Changes) -> Result<(), String> {
        let write = |db: &mut Connection| -> Result<(), Trouble> {
            let write = db.transaction_with_behavior(Immediate)?;
            put(&write, changes)?;
            // On the disk when it returns (`synchronous`).
            Ok(write.commit()?)
        };
        write(&mut self.db).map_err(|e| e.to_string())
    }
}

/// Why the file was not read or written.
enum Trouble {
    /// What it holds makes no sense. Nothing is lost that cannot be read again.
    Damaged(String),
    InUse,
    /// The disk is full, a right is missing: the file may be good.
    Other(String),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trouble::InUse => f.write_str(tr("another program is using it", "un autre programme l'utilise")),
            Trouble::Damaged(why) | Trouble::Other(why) => f.write_str(why),
        }
    }
}

impl From<rusqlite::Error> for Trouble {
    fn from(e: rusqlite::Error) -> Trouble {
        use rusqlite::Error::*;
        let why = e.to_string();
        match (e.sqlite_error_code(), e) {
            (Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked), _) => Trouble::InUse,
            // `Unknown` is what SQLite says of a table or a column that is not there: our questions are always the same.
            (Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase | ErrorCode::Unknown), _) => {
                Trouble::Damaged(why)
            }
            (_, FromSqlConversionFailure(..) | InvalidColumnType(..) | QueryReturnedNoRows) => Trouble::Damaged(why),
            _ => Trouble::Other(why),
        }
    }
}

fn renew(file: &Path) -> Result<Connection, String> {
    config::set_aside(file).map_err(|e| e.to_string())?;
    connect(file).map_err(|e| e.to_string())
}

/// The database at `file`, its tables made or brought up to date.
fn connect(file: &Path) -> Result<Connection, Trouble> {
    let mut db = Connection::open(file)?;
    db.busy_timeout(PATIENCE)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    // What was saved outlives a power cut: a claim forgotten is an entry of ours taken for another's.
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "cache_size", -16_000)?;
    let write = db.transaction_with_behavior(Immediate)?;
    let version: i64 = write.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let tables: i64 = write.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    let known = usize::try_from(version).ok().filter(|v| *v <= MIGRATIONS.len() && (*v > 0) == (tables > 0));
    let Some(known) = known else { return Err(Trouble::Damaged("another version".into())) };
    for migration in &MIGRATIONS[known..] {
        write.execute_batch(migration)?;
    }
    write.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
    write.commit()?;
    Ok(db)
}

fn read(db: &Connection) -> Result<Saved, Trouble> {
    let (head, roster, claims) = db.query_row("SELECT head, roster, claims FROM progress", [], |row| {
        Ok((row.get::<_, Option<String>>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, Option<String>>(2)?))
    })?;
    let mut saved = Saved { head: known(head)?, roster: known(roster)?, claims: known(claims)?, ..Saved::default() };
    let mut paths = db.prepare("SELECT path, row FROM paths")?;
    let mut rows = paths.query([])?;
    while let Some(row) = rows.next()? {
        let text = text(row, 0)?;
        let path = VaultPath::new(text).ok().filter(|path| path.as_str() == text);
        let Some(path) = path else { return Err(Trouble::Damaged("not a path".into())) };
        saved.rows.insert(path, json(self::text(row, 1)?)?);
    }
    let mut sent = db.prepare("SELECT piece FROM sent ORDER BY id")?;
    let mut rows = sent.query([])?;
    while let Some(row) = rows.next()? {
        saved.sent.push(json(text(row, 0)?)?);
    }
    Ok(saved)
}

fn text<'a>(row: &'a Row<'_>, at: usize) -> Result<&'a str, Trouble> {
    row.get_ref(at)?.as_str().map_err(|e| Trouble::Damaged(e.to_string()))
}

fn json<T: DeserializeOwned>(text: &str) -> Result<T, Trouble> {
    serde_json::from_str(text).map_err(|e| Trouble::Damaged(e.to_string()))
}

fn known<T: DeserializeOwned + Default>(text: Option<String>) -> Result<T, Trouble> {
    text.map_or(Ok(T::default()), |text| json(&text))
}

fn put(write: &Transaction<'_>, changes: &Changes) -> Result<(), Trouble> {
    fn written(value: &impl Serialize) -> Result<String, Trouble> {
        serde_json::to_string(value).map_err(|e| Trouble::Other(e.to_string()))
    }
    let Changes { head, roster, rows, claims, sent, clear_sent } = changes;
    let head = head.as_ref().map(written).transpose()?;
    let roster = roster.as_ref().map(written).transpose()?;
    let claims = claims.as_ref().map(written).transpose()?;
    if head.is_some() || roster.is_some() || claims.is_some() {
        // What did not change is NULL here, and stays.
        let set =
            "UPDATE progress SET head = ifnull(?1, head), roster = ifnull(?2, roster), claims = ifnull(?3, claims)";
        write.execute(set, params![head, roster, claims])?;
    }
    let mut keep = write.prepare_cached("INSERT OR REPLACE INTO paths (path, row) VALUES (?1, ?2)")?;
    let mut forget = write.prepare_cached("DELETE FROM paths WHERE path = ?1")?;
    for (path, row) in rows {
        if row.is_empty() {
            forget.execute([path.as_str()])?;
        } else {
            keep.execute([path.as_str(), &written(row)?])?;
        }
    }
    if *clear_sent {
        write.execute("DELETE FROM sent", [])?;
    }
    let mut add = write.prepare_cached("INSERT INTO sent (piece) VALUES (?1)")?;
    for piece in sent {
        add.execute([written(piece)?])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
