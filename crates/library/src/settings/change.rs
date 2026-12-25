//! Changing a setting while the library works.

use logic::{lang::tr, path::VaultPath};

use super::{SETTINGS_PATH, Settings};
use crate::{library::Exclusive, traits::LibraryError};

/// A program that writes all the time can win many turns in a row; one that always does is not waited for.
const TRIES: usize = 1000;

impl Exclusive<'_> {
    /// Changes the settings on disk, then those in use. The file is read again first, so what a sync, another
    /// copy of the program or a hand wrote there stays; written to in between, it is read and changed again, so
    /// `edit` may run several times. One that is not a settings object is left as it is, and nothing changes.
    pub fn change_settings(&self, mut edit: impl FnMut(&mut Settings)) -> Result<(), LibraryError> {
        let path = VaultPath::new(SETTINGS_PATH)?;
        for _ in 0..TRIES {
            let mut settings = Settings::clone(&self.settings());
            let was = match self.vault().read(&path) {
                Err(LibraryError::NotFound(_)) => None,
                read => Some(read?),
            };
            if let Some(was) = &was {
                settings = settings.reloaded(was).ok_or_else(|| {
                    let why = tr("the settings cannot be read", "les réglages ne peuvent pas être lus");
                    LibraryError::Invalid(format!("{path}: {why}"))
                })?;
            }
            edit(&mut settings);
            self.assert_active()?;
            let new = settings.to_json()?;
            let written = match &was {
                Some(was) => self.vault().replace(&path, was.as_bytes(), new.as_bytes()),
                None => self.vault().create(&path, new.as_bytes()),
            };
            match written {
                Err(LibraryError::Changed(_) | LibraryError::NotFound(_) | LibraryError::NameTaken(_)) => {}
                done => return done.map(|()| self.set_settings(settings)),
            }
        }
        Err(LibraryError::Changed(path))
    }
}
