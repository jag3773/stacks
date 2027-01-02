use logic::{
    documents::{Page, carried, indexed, is_full},
    path::VaultPath,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior::Immediate, params};

use super::{Content, Reading, code, read};
use crate::index::FileRow;

pub(super) fn place(db: &mut Connection, file: &FileRow, hash: &str) -> rusqlite::Result<Content> {
    let write = db.transaction_with_behavior(Immediate)?;
    write.execute("INSERT INTO contents(hash, state) VALUES (?1, 0) ON CONFLICT DO NOTHING", [hash])?;
    let content =
        write.query_row("SELECT id, state, tries, done FROM contents WHERE hash = ?1", [hash], read::content)?;
    write.execute(
        "INSERT OR REPLACE INTO files(path, size, mtime, content) VALUES (?1, ?2, ?3, ?4)",
        params![file.path.as_str(), file.size as i64, file.mtime_ns, content.id],
    )?;
    write.commit()?;
    Ok(content)
}

pub(super) fn forget(db: &mut Connection, files: &[VaultPath]) -> rusqlite::Result<()> {
    let write = db.transaction_with_behavior(Immediate)?;
    for file in files {
        write.prepare_cached("DELETE FROM files WHERE path = ?1")?.execute([file.as_str()])?;
    }
    write.commit()
}

pub(super) fn set_stale(db: &mut Connection, files: &[VaultPath]) -> rusqlite::Result<()> {
    let write = db.transaction_with_behavior(Immediate)?;
    for file in files {
        write.prepare_cached("UPDATE files SET stale = 1 WHERE path = ?1")?.execute([file.as_str()])?;
    }
    write.commit()
}

pub(super) fn sweep(db: &mut Connection, spared: Option<&str>) -> rusqlite::Result<()> {
    let write = db.transaction_with_behavior(Immediate)?;
    let sql = "SELECT id FROM contents WHERE id NOT IN (SELECT content FROM files)
               AND (?1 IS NULL OR substr(hash, 1, length(?1)) <> ?1)";
    let left: Vec<i64> =
        write.prepare_cached(sql)?.query_map([spared], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
    for content in left {
        clear(&write, content)?;
        write.execute("DELETE FROM contents WHERE id = ?1", [content])?;
    }
    write.commit()
}

fn clear(write: &Transaction, content: i64) -> rusqlite::Result<()> {
    write.execute("DELETE FROM grams WHERE rowid IN (SELECT id FROM pages WHERE content = ?1)", [content])?;
    write.execute("DELETE FROM pages WHERE content = ?1", [content]).map(drop)
}

pub(super) fn begin(db: &Connection, content: i64) -> rusqlite::Result<()> {
    db.execute("UPDATE contents SET tries = tries + 1 WHERE id = ?1", [content]).map(drop)
}

pub(super) fn add(db: &mut Connection, content: i64, pages: &[Page]) -> rusqlite::Result<()> {
    let write = db.transaction_with_behavior(Immediate)?;
    let done = "SELECT done FROM contents WHERE id = ?1";
    let Some(done) = write.query_row(done, [content], |row| row.get::<_, i64>(0)).optional()? else { return Ok(()) };
    for (ord, page) in (done..).zip(pages) {
        write
            .prepare_cached("INSERT INTO pages(content, ord, number, text) VALUES (?1, ?2, ?3, ?4)")?
            .execute(params![content, ord, page.number.map(|n| n as i64), page.text])?;
    }
    refresh(&write, content, done)?;
    write.execute(
        "UPDATE contents SET done = done + ?2, tries = 0 WHERE id = ?1",
        params![content, pages.len() as i64],
    )?;
    write.commit()
}

fn refresh(write: &Transaction, content: i64, done: i64) -> rusqlite::Result<()> {
    let (mut after, mut known) = (String::new(), String::new());
    let mut pages = write.prepare_cached("SELECT id, ord, text FROM pages WHERE content = ?1 ORDER BY ord DESC")?;
    let mut pages = pages.query([content])?;
    while let Some(page) = pages.next()? {
        let (id, text) = (page.get::<_, i64>(0)?, page.get_ref(2)?.as_str()?);
        let before = page.get::<_, i64>(1)? < done;
        if before && is_full(known.trim_start()) {
            break;
        }
        if !before || !text.trim().is_empty() {
            if before {
                write.prepare_cached("DELETE FROM grams WHERE rowid = ?1")?.execute([id])?;
            }
            write
                .prepare_cached("INSERT INTO grams(rowid, text) VALUES (?1, ?2)")?
                .execute(params![id, indexed(text, after.trim_start())])?;
        }
        after = carried(text, &after);
        if before {
            known = carried(text, &known);
        }
    }
    Ok(())
}

pub(super) fn finish(db: &mut Connection, content: i64, reading: Reading) -> rusqlite::Result<()> {
    let write = db.transaction_with_behavior(Immediate)?;
    let text = "SELECT EXISTS(SELECT 1 FROM pages WHERE content = ?1 AND trim(text, char(9, 10, 32, 160)) <> '')";
    let reading = match reading {
        Reading::Read if !write.query_row(text, [content], |row| row.get(0))? => Reading::NoText,
        reading => reading,
    };
    if matches!(reading, Reading::NoText | Reading::Locked) {
        clear(&write, content)?;
    }
    write.execute("UPDATE contents SET state = ?2, tries = 0 WHERE id = ?1", [content, code(reading)])?;
    write.commit()
}
