use logic::path::VaultPath;

use super::{Settings, setting_path};
use crate::field_map::{BaseFields, match_properties};

impl Settings {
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

    pub fn follow_rename(&mut self, from: &VaultPath, to: &VaultPath) -> bool {
        let follows = to.extension() == "base" && setting_path(&self.library_base).as_ref() == Some(from);
        if follows {
            self.library_base = to.to_string();
        }
        follows
    }
}
