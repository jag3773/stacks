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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    pub sources: Vec<BibSource>,
    pub label: String,
    pub missing: Vec<String>,
}

pub fn folder_scope(library: &[BibSource], folder: &VaultPath) -> Scope {
    let sources = library.iter().filter(|source| source.path.is_in(folder)).cloned().collect();
    Scope { sources, label: folder.to_string(), missing: Vec::new() }
}

pub fn base_scope(library: &[BibSource], yaml: &str) -> Scope {
    match parse_base(yaml).ok().and_then(|base| base_folder(&base)) {
        Some(folder) => folder_scope(library, &folder),
        None => {
            let label = tr("the library", "la bibliothèque").to_string();
            Scope { sources: library.to_vec(), label, missing: Vec::new() }
        }
    }
}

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

pub fn picker_refs(library: &[BibSource], names: &PropertyNames) -> Vec<CiteRef> {
    library.iter().filter_map(|source| cite_ref(&source.properties, names, &source.path)).collect()
}
