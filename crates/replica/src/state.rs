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

const MIGRATIONS: &[&str] =
    &[include_str!("../migrations/0001_state.sql"), include_str!("../migrations/0002_newcomer.sql")];

const PATIENCE: Duration = Duration::from_secs(3);

pub struct SavedState {
    db: Connection,
    file: PathBuf,
}

impl SavedState {
    pub fn of(folder: &Path) -> PathBuf {
        config::cache_dir().join(format!("{:016x}", config::folder_id(folder))).join("sync.sqlite")
    }

    pub fn place(folder: &Path) -> Result<PathBuf, String> {
        let file = SavedState::of(folder);
        let dir = file.parent().unwrap_or(&file);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let real = |path: &Path| fs::canonicalize(path).map_err(|e| e.to_string());
        if real(dir)?.starts_with(real(folder)?) {
            return Err(tr("the cache folder is inside the vault", "le dossier de cache est dans le coffre").into());
        }
        Ok(file)
    }

    pub fn open(file: &Path) -> Result<SavedState, String> {
        file.parent().map_or(Ok(()), fs::create_dir_all).map_err(|e| e.to_string())?;
        let db = match connect(file) {
            Err(Trouble::Damaged(_)) => renew(file)?,
            db => db.map_err(|e| e.to_string())?,
        };
        Ok(SavedState { db, file: file.to_path_buf() })
    }

    pub fn peek(file: &Path) -> Result<Option<Saved>, String> {
        if !file.try_exists().map_err(|e| e.to_string())? {
            return Ok(None);
        }
        let look = || -> Result<Saved, Trouble> {
            let mut db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            db.busy_timeout(PATIENCE)?;
            let now = db.transaction()?;
            read(&now)
        };
        look().map(Some).map_err(|e| e.to_string())
    }

    pub fn forget(file: &Path) -> Result<(), String> {
        config::remove_database(file).map_err(|e| e.to_string())
    }
}

impl State for SavedState {
    fn load(&mut self) -> Result<Saved, String> {
        match read(&self.db) {
            Err(Trouble::Damaged(_)) => {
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
            Ok(write.commit()?)
        };
        write(&mut self.db).map_err(|e| e.to_string())
    }
}

enum Trouble {
    Damaged(String),
    InUse,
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

fn connect(file: &Path) -> Result<Connection, Trouble> {
    let mut db = Connection::open(file)?;
    db.busy_timeout(PATIENCE)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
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
    let (texts, newcomer) = db.query_row("SELECT * FROM progress", [], |row| {
        Ok(([row.get::<_, Option<String>>("head")?, row.get("roster")?, row.get("claims")?], row.get("newcomer")))
    })?;
    let [head, roster, claims] = texts;
    let mut saved = Saved {
        head: known(head)?,
        roster: known(roster)?,
        claims: known(claims)?,
        newcomer: newcomer.unwrap_or_default(),
        ..Saved::default()
    };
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
    let Changes { head, roster, rows, claims, sent, clear_sent, newcomer } = changes;
    let head = head.as_ref().map(written).transpose()?;
    let roster = roster.as_ref().map(written).transpose()?;
    let claims = claims.as_ref().map(written).transpose()?;
    if head.is_some() || roster.is_some() || claims.is_some() {
        let set =
            "UPDATE progress SET head = ifnull(?1, head), roster = ifnull(?2, roster), claims = ifnull(?3, claims)";
        write.execute(set, params![head, roster, claims])?;
    }
    if let Some(newcomer) = newcomer {
        write.execute("UPDATE progress SET newcomer = ?1", [newcomer])?;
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
