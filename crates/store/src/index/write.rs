//! The rows of a file: written, replaced and removed together. Only `scan` calls this.

use logic::front::PropertyValue;
use platform::atomic::name_key;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::{State, names::link_key, parse::Parsed, search::spread};
use crate::walk::Entry;

pub(super) fn state(code: i64) -> State {
    match code {
        0 => State::Readable,
        1 => State::NotUtf8,
        2 => State::TooLarge,
        _ => State::Denied,
    }
}

fn code(state: State) -> i64 {
    match state {
        State::Readable => 0,
        State::NotUtf8 => 1,
        State::TooLarge => 2,
        State::Denied => 3,
    }
}

pub(super) fn folder(db: &Connection, entry: &Entry) -> rusqlite::Result<()> {
    db.prepare_cached("INSERT OR REPLACE INTO folders VALUES (?1, ?2)")?
        .execute(params![entry.path.as_str(), entry.disk_name()])
        .map(drop)
}

/// The file has a new date or spelling, and the same content.
pub(super) fn touch(db: &Connection, entry: &Entry) -> rusqlite::Result<()> {
    db.prepare_cached("UPDATE files SET size = ?2, mtime = ?3, disk_name = ?4 WHERE path = ?1")?
        .execute(params![entry.path.as_str(), entry.size as i64, entry.mtime_ns, entry.disk_name()])
        .map(drop)
}

pub(super) fn aliases(db: &Connection, id: i64) -> rusqlite::Result<Vec<String>> {
    db.prepare_cached("SELECT alias FROM aliases WHERE file = ?1 ORDER BY ord")?
        .query_map([id], |r| r.get(0))?
        .collect()
}

/// Removes a file and every row that comes from it.
pub(super) fn remove(db: &Connection, path: &str) -> rusqlite::Result<()> {
    let id: Option<i64> =
        db.prepare_cached("SELECT id FROM files WHERE path = ?1")?.query_row([path], |r| r.get(0)).optional()?;
    if let Some(id) = id {
        db.prepare_cached("DELETE FROM search WHERE rowid = ?1")?.execute([id])?;
        // The other tables follow (`ON DELETE CASCADE`).
        db.prepare_cached("DELETE FROM files WHERE id = ?1")?.execute([id])?;
    }
    Ok(())
}

/// Writes a file in place of what the index had at its path.
pub(super) fn put(
    db: &Connection,
    entry: &Entry,
    template: bool,
    state: State,
    hash: Option<&[u8]>,
    parsed: &Parsed,
    text: &str,
) -> rusqlite::Result<()> {
    let path = entry.path.as_str();
    remove(db, path)?;
    let note = entry.path.is_note();
    db.prepare_cached(
        "INSERT INTO files (path, disk_name, note, template, size, mtime, hash, state, title, words)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?
    .execute(params![
        path,
        entry.disk_name(),
        note,
        note && template,
        entry.size as i64,
        entry.mtime_ns,
        hash,
        code(state),
        parsed.title,
        parsed.words as i64,
    ])?;
    let id = db.last_insert_rowid();
    if !note {
        return Ok(());
    }
    let mut add = db.prepare_cached("INSERT INTO tags VALUES (?1, ?2, ?3, ?4)")?;
    for (ord, tag) in parsed.tags.iter().enumerate() {
        add.execute(params![id, ord as i64, tag, name_key(tag)])?;
    }
    let mut add = db.prepare_cached("INSERT INTO aliases VALUES (?1, ?2, ?3)")?;
    for (ord, alias) in parsed.aliases.iter().enumerate() {
        add.execute(params![id, ord as i64, alias])?;
    }
    let mut add = db.prepare_cached("INSERT INTO links VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
    for (ord, link) in parsed.links.iter().enumerate() {
        let key = link_key(&link.target);
        add.execute(params![id, ord as i64, link.line as i64, link.text, link.target, link.anchor, link.embed, key])?;
    }
    let mut add = db.prepare_cached("INSERT INTO properties VALUES (?1, ?2, ?3, ?4)")?;
    for (ord, (key, value)) in parsed.properties.iter().enumerate() {
        add.execute(params![id, ord as i64, key, to_json(value)])?;
    }
    // Found by its name, its heading and its aliases first, by its text next. A note that cannot be read is
    // still found by its name.
    let stem = entry.path.stem();
    let title = if parsed.title == stem { stem.to_string() } else { format!("{stem}\n{}", parsed.title) };
    let title = std::iter::once(&title).chain(&parsed.aliases).map(|t| spread(t)).collect::<Vec<_>>().join("\n");
    db.prepare_cached("INSERT INTO search(rowid, title, body) VALUES (?1, ?2, ?3)")?
        .execute(params![id, title, spread(text)])
        .map(drop)
}

fn to_json(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Text(s) => Value::from(s.as_str()),
        PropertyValue::Number(n) => Value::from(*n),
        PropertyValue::Bool(b) => Value::from(*b),
        PropertyValue::List(items) => Value::from(items.clone()),
        PropertyValue::Null => Value::Null,
    }
    .to_string()
}

pub(super) fn from_json(json: &str) -> PropertyValue {
    // Most are plain texts, and a list view reads a hundred thousand of them at once.
    if let Some(text) = json.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'))
        && !text.contains('\\')
    {
        return PropertyValue::Text(text.to_string());
    }
    match serde_json::from_str(json) {
        Ok(Value::String(s)) => PropertyValue::Text(s),
        Ok(Value::Number(n)) => n.as_f64().map_or(PropertyValue::Null, PropertyValue::Number),
        Ok(Value::Bool(b)) => PropertyValue::Bool(b),
        Ok(Value::Array(items)) => {
            PropertyValue::List(items.iter().filter_map(|item| item.as_str().map(String::from)).collect())
        }
        _ => PropertyValue::Null,
    }
}
