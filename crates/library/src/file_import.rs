use logic::{lang::tr, path::VaultPath};

use crate::{
    importers::detect::{Format, format_of},
    library::Library,
    settings::ImportChoices,
    traits::LibraryError,
    zotero_import::{Preview, plan_file, read_file},
};

pub fn plan(library: &Library, choices: &ImportChoices) -> Result<Preview, LibraryError> {
    let (file, bytes) = read_file(library, &choices.export_path)?;
    plan_bytes(library, file.as_str(), &file.parent(), &bytes, choices)
}

pub fn plan_outside(
    library: &Library,
    name: &str,
    bytes: &[u8],
    choices: &ImportChoices,
) -> Result<Preview, LibraryError> {
    plan_bytes(library, name, &VaultPath::root(), bytes, choices)
}

fn plan_bytes(
    library: &Library,
    file: &str,
    folder: &VaultPath,
    bytes: &[u8],
    choices: &ImportChoices,
) -> Result<Preview, LibraryError> {
    let refused = |why: &str| Err(LibraryError::Invalid(format!("{file} {why}")));
    match format_of(bytes, file) {
        Some(Format::Zotero) => refused(tr(
            "is a Better BibTeX JSON export. Use Import from Zotero, which also reads its collections.",
            "est un export Better BibTeX JSON. Utilisez l'import depuis Zotero, qui lit aussi ses collections.",
        )),
        None => refused(tr("isn't CSL-JSON, BibTeX or RIS.", "n'est ni du CSL-JSON, ni du BibTeX, ni du RIS.")),
        Some(format) => plan_file(library, format, file, bytes, choices, &|files, path| files.find(path, folder)),
    }
}
