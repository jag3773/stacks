//! What the engine remembers, read and written down.

use logic::path::VaultPath;

use super::Engine;
use crate::{
    error::SyncError,
    model::{Changes, Row},
};

impl Engine {
    /// The entry that last spoke of a path.
    pub(super) fn seq(&self, path: &VaultPath) -> u64 {
        self.saved.rows.get(path).and_then(|row| row.remote.as_ref()).map_or(0, |r| r.seq)
    }

    pub(super) fn row(&self, path: &VaultPath) -> Row {
        self.saved.rows.get(path).cloned().unwrap_or_default()
    }

    /// Writes the changes down, then holds them for true.
    pub(super) fn commit(&mut self, changes: Changes) -> Result<(), SyncError> {
        self.state.save(&changes).map_err(SyncError::State)?;
        let saved = &mut self.saved;
        saved.head = changes.head.unwrap_or(saved.head);
        if let Some(roster) = changes.roster {
            saved.roster = roster;
        }
        if let Some(claims) = changes.claims {
            saved.claims = claims;
        }
        if changes.clear_sent {
            saved.sent.clear();
        }
        saved.sent.extend(changes.sent);
        for (path, row) in changes.rows {
            match row.is_empty() {
                true => saved.rows.remove(&path),
                false => saved.rows.insert(path, row),
            };
        }
        Ok(())
    }
}
