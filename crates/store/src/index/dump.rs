//! The whole index as text, to compare two of them: same files, same text, however each was reached.

use std::{collections::BTreeMap, fmt::Write};

use rusqlite::types::ValueRef;
use sha2::{Digest, Sha256};

use super::Index;

/// Every table but `search`, by its paths: the numbers of the rows say nothing.
const TABLES: [(&str, &str); 6] = [
    (
        "files",
        "SELECT path, disk_name, note, template, size, mtime, hash, state, title, words FROM files ORDER BY path",
    ),
    ("folders", "SELECT path, disk_name FROM folders ORDER BY path"),
    ("tags", "SELECT f.path, t.ord, t.tag, t.key FROM tags t JOIN files f ON f.id = t.file ORDER BY f.path, t.ord"),
    ("aliases", "SELECT f.path, a.ord, a.alias FROM aliases a JOIN files f ON f.id = a.file ORDER BY f.path, a.ord"),
    (
        "links",
        "SELECT f.path, l.ord, l.line, l.text, l.target, l.anchor, l.embed, l.key
         FROM links l JOIN files f ON f.id = l.file ORDER BY f.path, l.ord",
    ),
    (
        "properties",
        "SELECT f.path, p.ord, p.key, p.value FROM properties p JOIN files f ON f.id = p.file ORDER BY f.path, p.ord",
    ),
];

impl Index {
    /// Every table, sorted, as text. The words of the search are summed up by a fingerprint for each file.
    /// For tests: it reads everything.
    pub fn dump(&self) -> String {
        let mut out = String::new();
        for (name, sql) in TABLES {
            let _ = writeln!(out, "[{name}]");
            for line in self.list(sql, [], |row| {
                let cells = (0..row.as_ref().column_count()).map(|at| row.get_ref(at).map(shown));
                Ok(cells.collect::<rusqlite::Result<Vec<_>>>()?.join("\t"))
            }) {
                let _ = writeln!(out, "{line}");
            }
        }
        let _ = writeln!(out, "[search]");
        for (path, words) in self.answer(self.words()) {
            let _ = writeln!(out, "{path}\t{words}");
        }
        out
    }

    /// For each file, a fingerprint of its words and their places.
    fn words(&self) -> rusqlite::Result<BTreeMap<String, String>> {
        self.db
            .execute_batch("CREATE VIRTUAL TABLE IF NOT EXISTS temp.words USING fts5vocab(main, search, instance)")?;
        let mut sums: BTreeMap<String, Sha256> = BTreeMap::new();
        let mut rows = self.db.prepare(
            "SELECT f.path, w.term, w.col, w.offset FROM temp.words w JOIN files f ON f.id = w.doc
             ORDER BY f.path, w.term, w.col, w.offset",
        )?;
        let mut rows = rows.query([])?;
        while let Some(row) = rows.next()? {
            let sum = sums.entry(row.get(0)?).or_default();
            for at in 1..4 {
                sum.update(shown(row.get_ref(at)?));
                sum.update("\t");
            }
        }
        Ok(sums.into_iter().map(|(path, sum)| (path, hex(&sum.finalize()[..8]))).collect())
    }
}

fn shown(value: ValueRef) -> String {
    match value {
        ValueRef::Null => "-".to_string(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(n) => n.to_string(),
        ValueRef::Text(text) => format!("{:?}", String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => hex(bytes),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
