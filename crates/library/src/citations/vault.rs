use logic::path::VaultPath;

use logic::lang::{number, tr};

use super::{Scope, base_scope, cited_by, folder_scope, without_bibliography};
use crate::{bibliography::BibSource, library::Library, traits::LibraryError};

pub fn library_sources(library: &Library) -> Result<Vec<BibSource>, LibraryError> {
    let source = |path| BibSource { properties: library.properties(&path).as_slice().to_vec(), path };
    Ok(library.reference_files()?.into_iter().map(source).collect())
}

pub fn scope_of(library: &Library, path: &VaultPath) -> Result<Scope, LibraryError> {
    let sources = library_sources(library)?;
    if library.is_reference(path) {
        let sources = sources.into_iter().filter(|s| s.path == *path).collect();
        return Ok(Scope { sources, label: path.stem().to_string(), missing: Vec::new() });
    }
    if !path.is_note() && path.extension() != "base" {
        return Ok(folder_scope(&sources, path));
    }
    let text = library.vault().read(path)?;
    if path.extension() == "base" {
        return Ok(base_scope(&sources, &text));
    }
    let resolve = |link: &str| library.links().resolve(link, path);
    Ok(cited_by(&sources, &library.settings().property_names, path, &without_bibliography(&text), &resolve))
}

pub fn scope_of_all(library: &Library, paths: &[VaultPath]) -> Result<Scope, LibraryError> {
    if let [one] = paths {
        return scope_of(library, one);
    }
    let sources = library_sources(library)?.into_iter().filter(|source| paths.contains(&source.path)).collect();
    let label = format!("{} {}", number(paths.len()), tr("selected notes", "notes sélectionnées"));
    Ok(Scope { sources, label, missing: Vec::new() })
}
