//! Importing a CSL-JSON, BibTeX, BibLaTeX or RIS file, with the matching, the preview, the report and the undo
//! of the Zotero import (`zotero_import`). Importing the file again, or a newer one, updates the notes the
//! first import made.

use logic::{lang::tr, path::VaultPath};

use crate::{
    importers::detect::{Format, format_of},
    library::Library,
    settings::ImportChoices,
    traits::LibraryError,
    zotero_import::{Preview, plan_file, read_file},
};

/// Reads the file of `choices.export_path` and decides everything. Nothing is written.
pub fn plan(library: &Library, choices: &ImportChoices) -> Result<Preview, LibraryError> {
    let hint = tr("Put the bibliography file in your vault and choose it.", "Mettez la bibliographie dans le coffre.");
    let (file, bytes) = read_file(library, &choices.export_path, hint)?;
    // A path of the file is relative to its folder.
    plan_bytes(library, file.as_str(), &file.parent(), &bytes, choices)
}

/// The same for a file that is not in the vault, read by the caller. The files it names are looked for in the vault.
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
