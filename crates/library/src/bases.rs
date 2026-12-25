//! The `.base` file that shows the library: writing a new one, and reading what one says of the library.
//! The format itself is in `logic::base`.

use logic::{
    base::{
        StarterBase, StarterField, base_display_names, base_folder, base_property_names, free_base_path, parse_base,
        starter_base,
    },
    lang::tr,
    path::VaultPath,
};

use crate::{
    field_map::BaseFields,
    library::{Library, folder_of},
    traits::LibraryError,
};

/// Creates a base over the references folder, with the views of the reading workflow, under the first free
/// name. It gives its path. When the settings name no base, the caller has them adopt this one, keeping the
/// fields (`Settings::adopt_base`).
pub fn create_library_base(library: &Library) -> Result<VaultPath, LibraryError> {
    let settings = library.settings();
    let names = settings.property_names.iter();
    let fields: Vec<StarterField> =
        names.map(|(key, name)| StarterField { key: key.as_str(), name, label: key.label() }).collect();
    let text = starter_base(&StarterBase {
        folder: folder_of(&settings.references_folder)?.as_str(),
        fields: &fields,
        statuses: &settings.statuses,
        formats: &settings.preferred_formats,
        legacy_pdf: &settings.legacy_pdf_property,
    });
    let vault = library.vault();
    loop {
        let path = VaultPath::new(&free_base_path(|p| VaultPath::new(p).is_ok_and(|p| vault.exists(&p))))?;
        library.assert_active()?;
        match vault.create(&path, text.as_bytes()) {
            // Another program just took the name.
            Err(LibraryError::NameTaken(_)) if vault.exists(&path) => {}
            done => return done.map(|()| path),
        }
    }
}

/// What a base says of the library it shows, with the properties of the notes in its folder.
pub fn read_library_base(library: &Library, path: &VaultPath) -> Result<BaseFields, LibraryError> {
    let base = parse_base(&library.vault().read(path)?)
        .map_err(|e| LibraryError::Invalid(format!("{} {path}: {e}.", tr("Couldn't use", "Impossible d'utiliser"))))?;
    let mut fields = BaseFields {
        properties: base_property_names(&base),
        display_names: base_display_names(&base),
        folder: base_folder(&base),
    };
    fields.add_properties_of_notes(library.vault())?;
    Ok(fields)
}
