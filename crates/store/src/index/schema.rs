//! The database file: where it is, how it is opened, and when it is thrown away. It holds nothing that is
//! not in the vault, so anything wrong with it has one answer: delete it and read the vault again.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, ErrorCode};
use sha2::{Digest, Sha256};

use crate::{
    error::StoreError,
    files::Vault,
    policy::{EntryInfo, Verdict},
};

/// What is in a database file.
pub(super) struct Tables {
    /// Of the tables and of what the code puts in them. Raise it when either changes: every file is made again.
    pub version: i32,
    pub made_by: &'static str,
}

/// The index of the notes.
pub(super) const INDEX: Tables = Tables { version: 2, made_by: include_str!("../../migrations/0001_init.sql") };

const BUILT: i32 = 0x5374_6b73;

/// The database of `vault`: `cache_dir/<vault>/index.sqlite`, where `<vault>` comes from the folder's real
/// place, the same for every way to it. A cache inside the notes is refused.
pub(super) fn place(vault: &Vault, cache_dir: &Path) -> Result<PathBuf, StoreError> {
    let id: String = Sha256::digest(vault.real_root().as_os_str().as_encoded_bytes())[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let dir = cache_dir.join(id);
    let failed = |e: std::io::Error| StoreError::Index(e.to_string());
    let real = std::path::absolute(&dir).map_err(failed)?;
    let real = real.ancestors().find_map(|at| {
        let rest = real.strip_prefix(at).ok()?;
        fs::canonicalize(at).ok().map(|found| found.join(rest))
    });
    if let Some(path) = real.and_then(|real| vault.relative(&real)) {
        let info = EntryInfo { path: &path, folder: true, size: 0, outside_root: false, other_device: false };
        if vault.policy().judge(&info) != Verdict::Skip {
            return Err(StoreError::Outside(path));
        }
    }
    fs::create_dir_all(&dir).map_err(failed)?;
    Ok(dir.join("index.sqlite"))
}

/// Opens the database, or makes a new one if there is none, if it cannot be read, or if an older version
/// of the app wrote it.
pub(super) fn open(file: &Path, tables: &Tables) -> Result<Connection, StoreError> {
    match connect(file, tables) {
        Ok(Some(db)) => Ok(db),
        Ok(None) => renew(file, tables),
        Err(e) if is_corrupt(&e) => renew(file, tables),
        Err(e) => Err(e.into()),
    }
}

/// Deletes the database and makes an empty one. A process that still has the old one open keeps reading
/// it until it opens the index again.
pub(super) fn renew(file: &Path, tables: &Tables) -> Result<Connection, StoreError> {
    for end in ["", "-wal", "-shm"] {
        let mut name = file.as_os_str().to_owned();
        name.push(end);
        match fs::remove_file(&name) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(StoreError::Index(e.to_string())),
            _ => {}
        }
    }
    // The folder may have gone with it.
    file.parent().map(fs::create_dir_all).transpose().map_err(|e| StoreError::Index(e.to_string()))?;
    connect(file, tables)?.ok_or_else(|| StoreError::Index("the new database has another version".into()))
}

/// The database at `file`, its tables created if it is empty; `None` if its version is another.
fn connect(file: &Path, of: &Tables) -> rusqlite::Result<Option<Connection>> {
    let mut db = Connection::open(file)?;
    // The app and the agent server may write at the same moment: one waits for the other.
    db.busy_timeout(Duration::from_secs(10))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    // A power cut may lose the last batch, never the database; the next refresh reads those files again.
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    db.pragma_update(None, "cache_size", -32_000)?;
    db.set_prepared_statement_cache_capacity(64);
    // Nothing to make: whoever only reads does not wait for a long write.
    if db.query_row("PRAGMA user_version", [], |row| row.get::<_, i32>(0))? == of.version {
        return Ok(Some(db));
    }
    let write = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version: i32 = write.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let tables: i64 = write.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    if version == 0 && tables == 0 {
        write.execute_batch(of.made_by)?;
        write.pragma_update(None, "user_version", of.version)?;
    } else if version != of.version {
        return Ok(None);
    }
    write.commit()?;
    Ok(Some(db))
}

/// Whether a whole read of the vault was finished. The mark is in the header of the database.
pub(super) fn is_built(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row("PRAGMA application_id", [], |row| row.get::<_, i32>(0)).map(|mark| mark == BUILT)
}

pub(super) fn set_built(db: &Connection) -> rusqlite::Result<()> {
    if is_built(db)? { Ok(()) } else { db.pragma_update(None, "application_id", BUILT) }
}

/// Empties every table.
pub(super) fn clear(db: &mut Connection) -> rusqlite::Result<()> {
    let write = db.transaction()?;
    write.execute_batch(
        "DELETE FROM links; DELETE FROM tags; DELETE FROM aliases; DELETE FROM properties; DELETE FROM files;
         DELETE FROM folders; INSERT INTO search(search) VALUES('delete-all'); PRAGMA application_id = 0;",
    )?;
    write.commit()
}

/// The file is damaged, or is not a database.
pub(super) fn is_corrupt(e: &rusqlite::Error) -> bool {
    matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase))
}
