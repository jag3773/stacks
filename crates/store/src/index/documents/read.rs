use std::collections::HashMap;

use logic::{
    documents::{Page, lengthen},
    path::VaultPath,
};
use rusqlite::{Connection, Row, params};

use super::{Content, Following, reading};

pub(super) fn content(row: &Row) -> rusqlite::Result<Content> {
    let count = |n: i64| n.max(0) as usize;
    Ok(Content { id: row.get(0)?, reading: reading(row.get(1)?), tries: count(row.get(2)?), done: count(row.get(3)?) })
}

pub(super) fn known(db: &Connection) -> rusqlite::Result<HashMap<VaultPath, Option<(u64, i64)>>> {
    let mut rows = db.prepare("SELECT path, size, mtime, stale FROM files")?;
    let rows = rows.query_map([], |row| {
        let stamp = (row.get::<_, i64>(1)? as u64, row.get(2)?);
        Ok((row.get::<_, String>(0)?, (!row.get::<_, bool>(3)?).then_some(stamp)))
    })?;
    rows.filter_map(|row| row.map(|(path, was)| Some((VaultPath::new(&path).ok()?, was))).transpose()).collect()
}

pub(super) fn files(db: &Connection) -> rusqlite::Result<Vec<(VaultPath, Content)>> {
    let sql = "SELECT c.id, c.state, c.tries, c.done, f.path FROM files f JOIN contents c ON c.id = f.content
               WHERE NOT f.stale ORDER BY f.path";
    let mut rows = db.prepare(sql)?;
    let rows = rows.query_map([], |row| Ok((row.get::<_, String>(4)?, content(row)?)))?;
    rows.filter_map(|row| row.map(|(path, content)| Some((VaultPath::new(&path).ok()?, content))).transpose()).collect()
}

pub(super) fn pages_with(db: &Connection, grams: &[String]) -> rusqlite::Result<HashMap<i64, Vec<usize>>> {
    let mut out: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut add = |row: &Row| {
        out.entry(row.get(0)?).or_default().push(row.get::<_, i64>(1)? as usize);
        Ok(())
    };
    if grams.is_empty() {
        let mut rows = db.prepare("SELECT content, ord FROM pages ORDER BY content, ord")?;
        rows.query_map([], &mut add)?.collect::<rusqlite::Result<()>>()?;
    } else {
        let all: Vec<String> = grams.iter().map(|gram| format!("\"{}\"", gram.replace('"', "\"\""))).collect();
        let sql = "SELECT content, ord FROM pages WHERE id IN (SELECT rowid FROM grams WHERE grams MATCH ?1)
                   ORDER BY content, ord";
        let mut rows = db.prepare(sql)?;
        rows.query_map([all.join(" AND ")], &mut add)?.collect::<rusqlite::Result<()>>()?;
    }
    Ok(out)
}

pub(super) fn page(
    db: &Connection,
    content: i64,
    ord: usize,
    following: &mut Following,
) -> rusqlite::Result<Option<(Page, String)>> {
    let mut rows =
        db.prepare_cached("SELECT ord, number, text FROM pages WHERE content = ?1 AND ord >= ?2 ORDER BY ord")?;
    let mut rows = rows.query(params![content, ord as i64])?;
    let Some(first) = rows.next()?.filter(|row| row.get::<_, i64>(0).is_ok_and(|at| at == ord as i64)) else {
        return Ok(None);
    };
    let page = Page { number: first.get::<_, Option<i64>>(1)?.map(|n| n as usize), text: first.get(2)? };
    if !following.of.as_ref().is_some_and(|(of, pages)| *of == content && pages.contains(&ord)) {
        let (mut text, mut written) = (String::new(), None);
        while let Some(row) = rows.next()? {
            let next = row.get_ref(2)?.as_str()?;
            if written.is_none() && !next.trim().is_empty() {
                written = Some(row.get::<_, i64>(0)? as usize);
            }
            if lengthen(&mut text, next) {
                break;
            }
        }
        *following = Following { of: Some((content, ord..written.unwrap_or(usize::MAX))), text };
    }
    Ok(Some((page, following.text.clone())))
}
