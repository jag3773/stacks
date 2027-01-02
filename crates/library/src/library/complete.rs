use logic::path::VaultPath;

use super::{Exclusive, KeyInputs, Named, Properties, Sought, folder_of, identity::Identity};
use crate::{
    js::trim,
    metadata::types::ReferenceData,
    properties::PropertyKey::{self, *},
    text::as_text,
    traits::LibraryError,
};

const CLIPPED_FIELDS: &[PropertyKey] = &[
    Type,
    Title,
    Authors,
    Editors,
    Translators,
    Contributors,
    Year,
    Published,
    Publisher,
    Place,
    Journal,
    Volume,
    Issue,
    Pages,
    Edition,
    Series,
    Isbn,
    Issn,
    Doi,
    Language,
    Abstract,
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Completion<'a> {
    pub data: Option<&'a ReferenceData>,
    pub status: Option<&'a str>,
    pub capture_urls: &'a [&'a str],
    pub clipped: Option<&'a Properties>,
}

impl Exclusive<'_> {
    pub fn complete(&self, note: &VaultPath, what: &Completion) -> Result<VaultPath, LibraryError> {
        let settings = self.settings();
        let mut replace = Properties::default();
        for name in CLIPPED_FIELDS.iter().map(|key| settings.prop(*key)) {
            if let Some(clipped) = what.clipped {
                replace.set(name, clipped.get(name).clone());
            }
        }
        let folder = if self.is_reference(note) { note.parent() } else { folder_of(&settings.references_folder)? };
        let named = self.edit_and_move(note, &folder, |p| {
            let own;
            let basis = match what.data {
                Some(data) => data,
                None => {
                    let KeyInputs { title, family_names, year } = KeyInputs::of_note(note, p, &settings);
                    own = ReferenceData { title, family_names, year, ..ReferenceData::default() };
                    &own
                }
            };
            let inputs = KeyInputs::from(basis);
            let has = as_text(p.get(settings.prop(Citekey)));
            let citekey = match trim(&has) {
                "" => self.make_citekey(&inputs, Some(note))?,
                has => has.to_string(),
            };
            p.fill(&self.properties_for(basis, &citekey, what.status), &replace);
            Ok((self.format_name(&settings.filename_format, &citekey, &inputs), citekey))
        })?;
        let sought = what.data.map(Sought::from).unwrap_or_default();
        self.reserve(&named.path, &named.citekey, Identity::new(&sought, what.capture_urls));
        Ok(named.path)
    }

    pub fn regenerate_citekey(&self, note: &VaultPath) -> Result<Named, LibraryError> {
        let settings = self.settings();
        let named = self.edit_and_move(note, &note.parent(), |p| {
            let inputs = KeyInputs::of_note(note, p, &settings);
            let citekey = self.make_citekey(&inputs, Some(note))?;
            p.set(settings.prop(Citekey), citekey.as_str().into());
            Ok((self.format_name(&settings.filename_format, &citekey, &inputs), citekey))
        })?;
        self.reserve(&named.path, &named.citekey, Identity::default());
        Ok(named)
    }
}
