//! Filling a note that exists, and giving it its citekey and its name.

use logic::path::VaultPath;

use super::{Exclusive, KeyInputs, Named, Properties, Sought, folder_of, identity::Identity};
use crate::{
    js::trim,
    metadata::types::ReferenceData,
    properties::PropertyKey::{self, *},
    text::as_text,
    traits::LibraryError,
};

/// The fields a lookup knows better than a clipper's guess from the page. The URL and the status are not
/// among them.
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

/// What a note is completed with.
#[derive(Clone, Copy, Debug, Default)]
pub struct Completion<'a> {
    /// What a lookup found. Without it, the note's own properties name it.
    pub data: Option<&'a ReferenceData>,
    /// The status it gets if it has none.
    pub status: Option<&'a str>,
    /// Other URLs it was captured from, to recognise it by until the index reads its properties.
    pub capture_urls: &'a [&'a str],
    /// The note's properties as a clipper wrote them, read before the lookup: a looked-up value replaces
    /// one of these if it was not edited since.
    pub clipped: Option<&'a Properties>,
}

impl Exclusive<'_> {
    /// Fills the empty properties of a note, gives it a citekey if it has none, and names it by it, in the
    /// references folder. A note already there stays in its subfolder. It gives the note's new path.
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

    /// Makes the citekey again from the note's own properties, and renames the note by it.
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
