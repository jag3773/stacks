//! Which sources a folder, a base or a draft stands for. `library` is every source of the vault, in the
//! order they are to be read.

use std::collections::HashMap;

use logic::{
    base::{base_folder, parse_base},
    lang::tr,
    path::VaultPath,
};

use crate::{
    bibliography::BibSource,
    citation::{plain, property},
    cite::{CiteRef, cite_ref, pandoc_keys_in, wikilink_targets_in},
    properties::{PropertyKey, PropertyNames},
};

/// The sources a bibliography covers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    pub sources: Vec<BibSource>,
    /// What they are the sources of, to be shown.
    pub label: String,
    /// Citekeys a draft cites that are not in the library.
    pub missing: Vec<String>,
}

/// The sources of a folder and of the folders inside it.
pub fn folder_scope(library: &[BibSource], folder: &VaultPath) -> Scope {
    let sources = library.iter().filter(|source| source.path.is_in(folder)).cloned().collect();
    Scope { sources, label: folder.to_string(), missing: Vec::new() }
}

/// The sources of the folder a base requires, or the whole library when it requires none or cannot be
/// read. `yaml` is the text of the base.
// ponytail: the filters of a view are not applied, as in the plugin; pass its rows when the app has them.
pub fn base_scope(library: &[BibSource], yaml: &str) -> Scope {
    match parse_base(yaml).ok().and_then(|base| base_folder(&base)) {
        Some(folder) => folder_scope(library, &folder),
        None => {
            let label = tr("the library", "la bibliothèque").to_string();
            Scope { sources: library.to_vec(), label, missing: Vec::new() }
        }
    }
}

/// The sources a draft cites, with links or Pandoc's keys, each once, in the order of the draft. `resolve`
/// gives the note a link of the draft points to.
pub fn cited_by(
    library: &[BibSource],
    names: &PropertyNames,
    draft: &VaultPath,
    text: &str,
    resolve: &dyn Fn(&str) -> Option<VaultPath>,
) -> Scope {
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for (at, source) in library.iter().enumerate() {
        let key = property(&source.properties, names.get(PropertyKey::Citekey)).map(plain).unwrap_or_default();
        by_key.entry(key).or_insert(at);
    }
    let by_path: HashMap<&VaultPath, usize> = library.iter().enumerate().map(|(at, s)| (&s.path, at)).collect();
    let links = wikilink_targets_in(text).into_iter();
    let mut found: Vec<(usize, usize)> =
        links.filter_map(|(target, place)| Some((place, *by_path.get(&resolve(&target)?)?))).collect();
    let mut missing = Vec::new();
    for (key, place) in pandoc_keys_in(text) {
        match by_key.get(&key) {
            Some(at) => found.push((place, *at)),
            None => missing.push(key),
        }
    }
    found.sort_unstable();
    let mut sources: Vec<usize> = Vec::new();
    for (_, at) in found {
        if !sources.contains(&at) {
            sources.push(at);
        }
    }
    let sources = sources.into_iter().map(|at| library[at].clone()).collect();
    Scope { sources, label: draft.stem().to_string(), missing }
}

/// The sources as the picker searches them.
pub fn picker_refs(library: &[BibSource], names: &PropertyNames) -> Vec<CiteRef> {
    library.iter().filter_map(|source| cite_ref(&source.properties, names, &source.path)).collect()
}
