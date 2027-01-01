use logic::{lang::tr, path::VaultPath};

use super::{
    Exclusive, KeyInputs, Library, Properties, after, folder_of, links::unlink, properties::is_empty,
    rename::extension_as_written,
};
use crate::{js::trim, metadata::types::ReferenceData, properties::PropertyKey, text::as_text, traits::LibraryError};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Naming {
    pub citekey: Option<String>,
    pub inputs: KeyInputs,
}

impl From<&ReferenceData> for Naming {
    fn from(data: &ReferenceData) -> Self {
        Naming { citekey: None, inputs: data.into() }
    }
}

impl Library {
    pub fn link_attachment(&self, note: &VaultPath, file: &VaultPath, primary: bool) -> Result<bool, LibraryError> {
        let (link, ext, settings) = (self.link_to(file, note), file.extension(), self.settings());
        self.edit_properties(note, |p| {
            let name = settings.prop(PropertyKey::Attachments);
            let mut list = if is_empty(p.get(name)) { Vec::new() } else { values(p, name) };
            let files = |values: &[String]| -> Vec<VaultPath> {
                values.iter().filter_map(|v| self.resolve_link(v, note)).collect()
            };
            let linked = files(&list);
            if linked.contains(file) || list.iter().any(|v| unlink(v) == unlink(&link)) {
                return Ok(());
            }
            let legacy = files(&values(p, &settings.legacy_pdf_property));
            let has_format = legacy.iter().chain(&linked).any(|f| f.extension() == ext);
            list.insert(if primary && !has_format { 0 } else { list.len() }, link.clone());
            p.set(name, list.into());
            Ok(())
        })
    }

    fn attachment_name(&self, note: &VaultPath, known: &Naming) -> String {
        let (settings, p) = (self.settings(), self.properties(note));
        let mut inputs = KeyInputs::of_note(note, &p, &settings);
        inputs.title = match trim(&as_text(p.get(settings.prop(PropertyKey::Title)))) {
            "" => known.inputs.title.clone(),
            title => title.to_string(),
        };
        if inputs.family_names.is_empty() {
            inputs.family_names = known.inputs.family_names.clone();
        }
        inputs.year = inputs.year.or(known.inputs.year);
        let citekey = [self.citekey_of(note), known.citekey.clone().unwrap_or_default()];
        let citekey = citekey.iter().find(|k| !k.is_empty()).map_or(note.stem(), |k| k);
        self.format_name(&settings.attachment_filename_format, citekey, &inputs)
    }

    fn assert_editable(&self, note: &VaultPath) -> Result<(), LibraryError> {
        self.read_properties(note).map(|_| ())
    }
}

fn values(p: &Properties, name: &str) -> Vec<String> {
    match p.get(name) {
        logic::front::PropertyValue::List(items) => items.clone(),
        one => Some(as_text(one)).filter(|s| !s.is_empty()).into_iter().collect(),
    }
}

impl Exclusive<'_> {
    pub fn attach(&self, note: &VaultPath, file: &VaultPath, known: &Naming) -> Result<VaultPath, LibraryError> {
        self.assert_editable(note)?;
        let folder = folder_of(&self.settings().attachments_folder)?;
        let filed = self.move_to(file, &folder, &self.attachment_name(note, known))?;
        let Err(e) = self.link_attachment(note, &filed, true) else { return Ok(filed) };
        if filed == *file || self.vault().rename_and_relink(&filed, file).is_ok() {
            return Err(e);
        }
        Err(left_unlinked(&filed, e))
    }

    pub fn attach_new(
        &self,
        note: &VaultPath,
        bytes: &[u8],
        ext: &str,
        known: &Naming,
    ) -> Result<VaultPath, LibraryError> {
        self.assert_editable(note)?;
        self.assert_active()?;
        let folder = folder_of(&self.settings().attachments_folder)?;
        let filed = self.create_free(&folder, &self.attachment_name(note, known), ext, bytes)?;
        let Err(e) = self.link_attachment(note, &filed, true) else { return Ok(filed) };
        if self.vault().trash(&filed).is_ok() { Err(e) } else { Err(left_unlinked(&filed, e)) }
    }

    pub fn already_filed(
        &self,
        note: &VaultPath,
        file: &VaultPath,
        known: &Naming,
    ) -> Result<Option<VaultPath>, LibraryError> {
        let folder = folder_of(&self.settings().attachments_folder)?;
        let name = self.attachment_name(note, known);
        let target = folder.join(&format!("{name}.{}", extension_as_written(file)))?;
        let mut candidates = self.attachment_files(note);
        candidates.insert(0, target);
        if candidates.contains(file) {
            let filed = self.vault().list(&folder)?;
            let key = |p: &VaultPath| p.name().to_lowercase();
            candidates.extend(filed.into_iter().filter(|f| key(f) == key(file)));
        }
        let other = |c: &VaultPath| c.fold_key() != file.fold_key() && c.extension() == file.extension();
        candidates.retain(|c| other(c) && self.vault().exists(c));
        if candidates.is_empty() {
            return Ok(None);
        }
        let bytes = self.vault().read_bytes(file)?;
        Ok(candidates.into_iter().find(|c| self.vault().read_bytes(c).is_ok_and(|other| other == bytes)))
    }
}

fn left_unlinked(file: &VaultPath, e: LibraryError) -> LibraryError {
    let done = tr(
        "The file was filed, but its note does not link to it:",
        "Le fichier a été classé, mais sa note n'a pas de lien vers lui :",
    );
    after(&format!("{done} {file}."), e)
}
