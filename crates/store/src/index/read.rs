//! Questions to the index. A reader never fails: a damaged database answers nothing, and the next refresh
//! builds it again.

use std::{collections::HashMap, sync::Arc};

use logic::{front::PropertyValue, path::VaultPath};
use platform::atomic::name_key;
use rusqlite::{OptionalExtension, Row, params};

use super::{
    FileRow, Index, LinkRow, NoteRow,
    names::{Named, Names, link_key},
    write,
};

/// The columns `note_row` and `link_row` read.
const NOTE: &str = "SELECT id, path, disk_name, title, size, mtime, state, words, template FROM files WHERE note";
const LINK: &str = "SELECT f.path, l.target, l.anchor, l.embed, l.line, l.text
                    FROM links l JOIN files f ON f.id = l.file";

/// Rows end here: what the index wrote is a path of the vault.
pub(super) fn path(text: String) -> VaultPath {
    VaultPath::new(&text).unwrap_or_default()
}

fn note_row(row: &Row) -> rusqlite::Result<(i64, NoteRow)> {
    let note = NoteRow {
        path: path(row.get(1)?),
        disk_name: row.get(2)?,
        title: row.get(3)?,
        size: row.get::<_, i64>(4)? as u64,
        mtime_ns: row.get(5)?,
        state: write::state(row.get(6)?),
        words: row.get::<_, i64>(7)? as usize,
        template: row.get(8)?,
        tags: Vec::new(),
        aliases: Vec::new(),
    };
    Ok((row.get(0)?, note))
}

impl Index {
    /// Every note, in the order of the paths. Light rows: no text.
    pub fn notes(&self) -> Vec<NoteRow> {
        self.answer(self.all_notes())
    }

    fn all_notes(&self) -> rusqlite::Result<Vec<NoteRow>> {
        let lists = |sql: &str| -> rusqlite::Result<HashMap<i64, Vec<String>>> {
            let mut lists: HashMap<i64, Vec<String>> = HashMap::new();
            let mut rows = self.db.prepare_cached(sql)?;
            let mut rows = rows.query([])?;
            while let Some(row) = rows.next()? {
                lists.entry(row.get(0)?).or_default().push(row.get(1)?);
            }
            Ok(lists)
        };
        let mut tags = lists("SELECT file, tag FROM tags ORDER BY file, ord")?;
        let mut aliases = lists("SELECT file, alias FROM aliases ORDER BY file, ord")?;
        self.db
            .prepare_cached(&format!("{NOTE} ORDER BY path"))?
            .query_map([], |row| {
                let (id, mut note) = note_row(row)?;
                note.tags = tags.remove(&id).unwrap_or_default();
                note.aliases = aliases.remove(&id).unwrap_or_default();
                Ok(note)
            })?
            .collect()
    }

    pub fn note(&self, p: &VaultPath) -> Option<NoteRow> {
        let read = || -> rusqlite::Result<Option<NoteRow>> {
            let mut note = self.db.prepare_cached(&format!("{NOTE} AND path = ?1"))?;
            let Some((id, mut note)) = note.query_row([p.as_str()], note_row).optional()? else { return Ok(None) };
            let mut tags = self.db.prepare_cached("SELECT tag FROM tags WHERE file = ?1 ORDER BY ord")?;
            note.tags = tags.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            note.aliases = write::aliases(&self.db, id)?;
            Ok(Some(note))
        };
        self.answer(read())
    }

    /// Every visible file that is not a note, whatever its kind: `logic::files` says what the app shows.
    pub fn files(&self) -> Vec<FileRow> {
        self.list("SELECT path, disk_name, size, mtime FROM files WHERE NOT note ORDER BY path", [], |row| {
            Ok(FileRow {
                path: path(row.get(0)?),
                disk_name: row.get(1)?,
                size: row.get::<_, i64>(2)? as u64,
                mtime_ns: row.get(3)?,
            })
        })
    }

    /// Every visible folder, empty ones included.
    pub fn folders(&self) -> Vec<VaultPath> {
        self.list("SELECT path FROM folders ORDER BY path", [], |row| Ok(path(row.get(0)?)))
    }

    /// The notes under `folder`, however deep, in the order of the paths.
    pub fn in_folder(&self, folder: &VaultPath) -> Vec<VaultPath> {
        let sql = "SELECT path FROM files WHERE note AND (?1 = '' OR (path > ?2 AND path < ?3)) ORDER BY path";
        // `0` follows `/`.
        let (from, to) = (format!("{folder}/"), format!("{folder}0"));
        self.list(sql, params![folder.as_str(), from, to], |row| Ok(path(row.get(0)?)))
    }

    /// Every tag and how many notes have it, whatever its case, in alphabetical order.
    pub fn tags(&self) -> Vec<(String, u64)> {
        self.list("SELECT min(tag), count(*) FROM tags GROUP BY key ORDER BY key", [], |row| {
            Ok((row.get(0)?, row.get::<_, i64>(1)? as u64))
        })
    }

    /// The notes with this tag or one inside it: `a` finds `a/b`.
    pub fn with_tag(&self, tag: &str) -> Vec<VaultPath> {
        let key = name_key(tag.trim_start_matches('#'));
        let sql = "SELECT DISTINCT f.path FROM tags t JOIN files f ON f.id = t.file
                   WHERE t.key = ?1 OR (t.key > ?2 AND t.key < ?3) ORDER BY f.path";
        self.list(sql, params![key, format!("{key}/"), format!("{key}0")], |row| Ok(path(row.get(0)?)))
    }

    /// The properties of a note, in their order.
    pub fn properties(&self, p: &VaultPath) -> Vec<(String, PropertyValue)> {
        let sql =
            "SELECT p.key, p.value FROM properties p JOIN files f ON f.id = p.file WHERE f.path = ?1 ORDER BY ord";
        self.list(sql, [p.as_str()], |row| Ok((row.get(0)?, write::from_json(&row.get::<_, String>(1)?))))
    }

    /// The name of every property the notes have, the most used first.
    pub fn property_names(&self) -> Vec<String> {
        self.list("SELECT key FROM properties GROUP BY key ORDER BY count(*) DESC, key", [], |row| row.get(0))
    }

    /// The notes that have the property `key`, its name as written, and its value in each.
    pub fn with_property(&self, key: &str) -> Vec<(VaultPath, PropertyValue)> {
        let sql = "SELECT f.path, p.value FROM properties p JOIN files f ON f.id = p.file
                   WHERE p.key = ?1 ORDER BY f.path";
        self.list(sql, [key], |row| Ok((path(row.get(0)?), write::from_json(&row.get::<_, String>(1)?))))
    }

    /// The file that a link reaches from the note `from`: `Note`, `Folder/Note#Part|shown`, `[[Note]]`. The order
    /// is that of `Names::reach`.
    pub fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath> {
        self.answer(self.names()).and_then(|names| names.resolve(link, from))
    }

    /// `resolve`, for many links of one moment: whether the names changed is asked once.
    pub fn resolver(&self) -> impl Fn(&str, &VaultPath) -> Option<VaultPath> + use<> {
        let names = self.answer(self.names());
        move |link, from| names.as_ref().and_then(|names| names.resolve(link, from))
    }

    /// The links of a note, in their order.
    pub fn outgoing(&self, p: &VaultPath) -> Vec<LinkRow> {
        self.links(&format!("{LINK} WHERE f.path = ?1 ORDER BY l.ord"), [p.as_str()])
    }

    /// The links of the other notes that reach this file, by path then line.
    pub fn backlinks(&self, p: &VaultPath) -> Vec<LinkRow> {
        let mut keys = vec![link_key(p.name())];
        let aliases = "SELECT alias FROM aliases a JOIN files f ON f.id = a.file WHERE f.path = ?1";
        keys.extend(self.list(aliases, [p.as_str()], |row| row.get::<_, String>(0)).iter().map(|a| link_key(a)));
        keys.sort();
        keys.dedup();
        let mut found: Vec<LinkRow> = keys.iter().flat_map(|key| self.links_by_key(key)).collect();
        found.retain(|link| link.to.as_ref() == Some(p) && link.from != *p);
        found.sort_by(|a, b| (&a.from, a.line).cmp(&(&b.from, b.line)));
        found
    }

    /// The links with this key (`link_key`), whatever they reach.
    pub(crate) fn links_by_key(&self, key: &str) -> Vec<LinkRow> {
        self.links(&format!("{LINK} WHERE l.key = ?1 ORDER BY f.path, l.ord"), [key])
    }

    /// The notes that have links: the one at `p`, or those in it.
    pub(crate) fn linking_in(&self, p: &VaultPath) -> Vec<VaultPath> {
        let sql = "SELECT path FROM files WHERE (path = ?1 OR (path > ?2 AND path < ?3))
                   AND EXISTS (SELECT 1 FROM links WHERE file = files.id)";
        // `0` follows `/`.
        let (from, to) = (format!("{p}/"), format!("{p}0"));
        self.list(sql, params![p.as_str(), from, to], |row| Ok(path(row.get(0)?)))
    }

    /// The links no file answers, by path then line.
    pub fn unresolved(&self) -> Vec<LinkRow> {
        let mut all = self.all_links();
        all.retain(|link| link.to.is_none());
        all
    }

    /// Every link of the vault, for the graph.
    pub fn all_links(&self) -> Vec<LinkRow> {
        self.links(&format!("{LINK} ORDER BY f.path, l.ord"), [])
    }

    fn links(&self, sql: &str, params: impl rusqlite::Params) -> Vec<LinkRow> {
        let Some(names) = self.answer(self.names()) else { return Vec::new() };
        self.list(sql, params, |row| {
            let (from, target, anchor) =
                (path(row.get(0)?), row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?);
            // Without a name, a link stays in its note.
            let to = if target.is_empty() { Some(from.clone()) } else { names.reach(&target, &from) };
            let (embed, line) = (row.get(3)?, row.get::<_, i64>(4)? as usize);
            Ok(LinkRow { from, to, target, anchor, embed, line, text: row.get(5)? })
        })
    }

    /// The names of every file, read once and kept until one changes, here or in another process.
    pub(super) fn names(&self) -> rusqlite::Result<Option<Arc<Names>>> {
        let state: i64 = self.db.prepare_cached("PRAGMA data_version")?.query_row([], |row| row.get(0))?;
        if let Some((read_at, names)) = &*self.names.borrow()
            && *read_at == state
        {
            return Ok(Some(names.clone()));
        }
        let mut aliases: HashMap<i64, Vec<String>> = HashMap::new();
        let mut rows = self.db.prepare_cached("SELECT file, alias FROM aliases ORDER BY file, ord")?;
        let mut rows = rows.query([])?;
        while let Some(row) = rows.next()? {
            aliases.entry(row.get(0)?).or_default().push(row.get(1)?);
        }
        let files = self
            .db
            .prepare_cached("SELECT id, path, template FROM files")?
            .query_map([], |row| {
                let aliases = aliases.remove(&row.get(0)?).unwrap_or_default();
                Ok(Named { path: path(row.get(1)?), template: row.get(2)?, aliases })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let names = Arc::new(Names::new(files));
        *self.names.borrow_mut() = Some((state, names.clone()));
        Ok(Some(names))
    }

    /// The names as they are, and as they will be once `from` is called `to`.
    pub(crate) fn names_around(&self, from: &VaultPath, to: &VaultPath) -> Option<(Arc<Names>, Names)> {
        self.answer(self.names()).map(|names| (names.clone(), names.renamed(from, to)))
    }

    /// The names as they are, and without this file.
    pub(crate) fn names_without(&self, gone: &VaultPath) -> Option<(Arc<Names>, Names)> {
        self.answer(self.names()).map(|names| (names.clone(), names.without(gone)))
    }

    /// The rows of a question.
    pub(super) fn list<T>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        row: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Vec<T> {
        let read = || self.db.prepare_cached(sql)?.query_map(params, row)?.collect();
        self.answer(read())
    }
}
