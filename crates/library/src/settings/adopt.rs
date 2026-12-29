//! Settings that follow the vault: the base that shows the library, and its renames.

use logic::path::VaultPath;

use super::{Settings, setting_path};
use crate::field_map::{BaseFields, match_properties};

impl Settings {
    /// Takes the `.base` file at `path` for the one that shows the library. The folder it requires
    /// becomes the references folder, and each field is matched again to its properties, unless
    /// `keep_fields` (a base just made from the fields as they are). `base` is `None` when the file could
    /// not be read: only its path is taken.
    pub fn adopt_base(&mut self, path: &str, base: Option<&BaseFields>, keep_fields: bool) {
        self.library_base = path.to_string();
        let Some(base) = base else { return };
        if let Some(folder) = &base.folder {
            self.move_references(folder);
        }
        if !keep_fields && !base.properties.is_empty() {
            self.property_names = match_properties(&base.properties, &base.display_names);
        }
    }

    /// An attachments folder inside the references folder moves with it; one elsewhere stays.
    fn move_references(&mut self, folder: &VaultPath) {
        let from = setting_path(&self.references_folder);
        let attachments = setting_path(&self.attachments_folder);
        if let (Some(from), Some(attachments)) = (from, attachments)
            && from != *folder
            && attachments.is_in(&from)
        {
            self.attachments_folder = format!("{folder}{}", &attachments.as_str()[from.as_str().len()..]);
        }
        self.references_folder = folder.to_string();
    }

    /// Follows the library's base when a file is renamed or moved. True when the settings changed.
    pub fn follow_rename(&mut self, from: &VaultPath, to: &VaultPath) -> bool {
        let follows = to.extension() == "base" && setting_path(&self.library_base).as_ref() == Some(from);
        if follows {
            self.library_base = to.to_string();
        }
        follows
    }
}
