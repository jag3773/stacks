use logic::{front::PropertyValue, path::VaultPath};
use rusqlite::{OptionalExtension, params};

use super::{Index, write};
use crate::stamp::Stamp;

impl Index {
    pub fn properties_at(&self, p: &VaultPath, state: &Stamp) -> Option<Vec<(String, PropertyValue)>> {
        let known = "SELECT id FROM files
                     WHERE path = ?1 AND size = ?2 AND mtime = ?3 AND note AND NOT template AND state = 0";
        let id = || -> rusqlite::Result<Option<i64>> {
            let mut known = self.db.prepare_cached(known)?;
            known.query_row(params![p.as_str(), state.size as i64, state.mtime_ns], |row| row.get(0)).optional()
        };
        let id = self.answer(id())?;
        Some(self.list("SELECT key, value FROM properties WHERE file = ?1 ORDER BY ord", [id], |row| {
            Ok((row.get(0)?, write::from_json(&row.get::<_, String>(1)?)))
        }))
    }

    pub fn called(&self, name: &str) -> Vec<VaultPath> {
        self.answer(self.names()).map(|names| names.called(name)).unwrap_or_default()
    }
}
