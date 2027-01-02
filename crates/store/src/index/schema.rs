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

pub(super) struct Tables {
    pub version: i32,
    pub made_by: &'static str,
}

pub(super) const INDEX: Tables = Tables { version: 2, made_by: include_str!("../../migrations/0001_init.sql") };

const BUILT: i32 = 0x5374_6b73;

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

pub(super) fn open(file: &Path, tables: &Tables) -> Result<Connection, StoreError> {
    match connect(file, tables) {
        Ok(Some(db)) => Ok(db),
        Ok(None) => renew(file, tables),
        Err(e) if is_corrupt(&e) => renew(file, tables),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn renew(file: &Path, tables: &Tables) -> Result<Connection, StoreError> {
    for end in ["", "-wal", "-shm"] {
        let mut name = file.as_os_str().to_owned();
        name.push(end);
        match fs::remove_file(&name) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(StoreError::Index(e.to_string())),
            _ => {}
        }
    }
    file.parent().map(fs::create_dir_all).transpose().map_err(|e| StoreError::Index(e.to_string()))?;
    connect(file, tables)?.ok_or_else(|| StoreError::Index("the new database has another version".into()))
}

fn connect(file: &Path, of: &Tables) -> rusqlite::Result<Option<Connection>> {
    let mut db = Connection::open(file)?;
    db.busy_timeout(Duration::from_secs(10))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    db.pragma_update(None, "cache_size", -32_000)?;
    db.set_prepared_statement_cache_capacity(64);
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

pub(super) fn is_built(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row("PRAGMA application_id", [], |row| row.get::<_, i32>(0)).map(|mark| mark == BUILT)
}

pub(super) fn set_built(db: &Connection) -> rusqlite::Result<()> {
    if is_built(db)? { Ok(()) } else { db.pragma_update(None, "application_id", BUILT) }
}

pub(super) fn clear(db: &mut Connection) -> rusqlite::Result<()> {
    let write = db.transaction()?;
    write.execute_batch(
        "DELETE FROM links; DELETE FROM tags; DELETE FROM aliases; DELETE FROM properties; DELETE FROM files;
         DELETE FROM folders; INSERT INTO search(search) VALUES('delete-all'); PRAGMA application_id = 0;",
    )?;
    write.commit()
}

pub(super) fn is_corrupt(e: &rusqlite::Error) -> bool {
    matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase))
}
