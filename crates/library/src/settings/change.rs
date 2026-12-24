//! Changing a setting while the library works.

use logic::{lang::tr, path::VaultPath};

use super::{SETTINGS_PATH, Settings};
use crate::{library::Exclusive, traits::LibraryError};

impl Exclusive<'_> {
    /// Changes the settings on disk, then those in use. The file is read again first, so what a sync or a
    /// hand wrote there stays. One that is not a settings object is left as it is, and nothing changes.
    pub fn change_settings(&self, edit: impl FnOnce(&mut Settings)) -> Result<(), LibraryError> {
        let path = VaultPath::new(SETTINGS_PATH)?;
        let mut settings = Settings::clone(&self.settings());
        if self.vault().exists(&path) {
            settings = settings.reloaded(&self.vault().read(&path)?).ok_or_else(|| {
                let why = tr("the settings cannot be read", "les réglages ne peuvent pas être lus");
                LibraryError::Invalid(format!("{path}: {why}"))
            })?;
        }
        edit(&mut settings);
        self.assert_active()?;
        settings.save(self.vault())?;
        self.set_settings(settings);
        Ok(())
    }
}
