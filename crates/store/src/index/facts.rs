//! What a list view asks: the same few properties of every note of a folder, read in one go.

use logic::{front::PropertyValue, path::VaultPath};
use rusqlite::params;

use super::{Index, read::path, write};

/// Which notes, and what is wanted of them. What is not asked is not read.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    /// The notes under it, however deep. The root: all.
    pub folder: VaultPath,
    /// Properties, by their name as written, each once.
    pub keys: Vec<String>,
    pub tags: bool,
}

/// A note, as it was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub path: VaultPath,
    pub size: u64,
    pub mtime_ns: i64,
    /// Empty when they were not asked.
    pub tags: Vec<String>,
    /// One for each key asked, in their order: `None` when the note does not have it, `Null` when it is there
    /// without a value.
    pub values: Vec<Option<PropertyValue>>,
}

impl Index {
    /// The notes and what was asked of them, in the order of the paths. Templates are left out: they have no
    /// property of their own.
    pub fn facts(&self, asked: &Asked) -> Vec<Facts> {
        self.answer(self.read_facts(asked))
    }

    fn read_facts(&self, asked: &Asked) -> rusqlite::Result<Vec<Facts>> {
        // One state of the index for all the questions.
        let read = self.db.unchecked_transaction()?;
        let (from, to) = (format!("{}/", asked.folder), format!("{}0", asked.folder));
        let sql = "SELECT id, path, size, mtime FROM files
                   WHERE note AND NOT template AND (?1 = '' OR (path > ?2 AND path < ?3)) ORDER BY path";
        // Where each file is in `out`, by its number in the index: those follow each other.
        let (mut places, mut out) = (Vec::<Option<usize>>::new(), Vec::new());
        let mut files = read.prepare_cached(sql)?;
        let mut rows = files.query(params![asked.folder.as_str(), from, to])?;
        while let Some(row) = rows.next()? {
            let id = row.get::<_, u32>(0)? as usize;
            if places.len() <= id {
                places.resize(id + 1, None);
            }
            places[id] = Some(out.len());
            out.push(Facts {
                path: path(row.get(1)?),
                size: row.get::<_, i64>(2)? as u64,
                mtime_ns: row.get(3)?,
                tags: Vec::new(),
                values: vec![None; asked.keys.len()],
            });
        }
        if !asked.keys.is_empty() {
            // The whole table in its order, which is that of the disk: to look up the many notes of each key costs
            // half as much again. A key written twice in a note counts as its first, as everywhere.
            let mut values = read.prepare_cached("SELECT file, key, value FROM properties")?;
            let mut rows = values.query([])?;
            while let Some(row) = rows.next()? {
                let key = row.get_ref(1)?.as_str().unwrap_or_default();
                if let Some(n) = asked.keys.iter().position(|asked| asked == key)
                    && let Some(Some(at)) = places.get(row.get::<_, u32>(0)? as usize)
                {
                    let json = row.get_ref(2)?.as_str().unwrap_or_default();
                    out[*at].values[n].get_or_insert_with(|| write::from_json(json));
                }
            }
        }
        if asked.tags {
            let mut tags = read.prepare_cached("SELECT file, tag FROM tags ORDER BY file, ord")?;
            let mut rows = tags.query([])?;
            while let Some(row) = rows.next()? {
                if let Some(Some(at)) = places.get(row.get::<_, u32>(0)? as usize) {
                    out[*at].tags.push(row.get(1)?);
                }
            }
        }
        Ok(out)
    }
}
