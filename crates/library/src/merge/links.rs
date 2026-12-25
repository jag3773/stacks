//! The links to the note that goes, pointed at the one that stays.

use logic::{
    front::{self, PropertyValue},
    lang::tr,
    path::VaultPath,
};

use super::mention::Names;
use crate::{
    duplicates::split_note,
    library::{Library, Properties},
    links::{FoundLink, find_links, relink},
    traits::LibraryError,
};

/// Two paths of one file, on any disk.
pub(super) fn same(a: &VaultPath, b: &VaultPath) -> bool {
    a.fold_key() == b.fold_key()
}

/// The file a link found in the text of `source` leads to.
pub(super) fn leads_to(library: &Library, link: &FoundLink, source: &VaultPath) -> Option<VaultPath> {
    if link.target.is_empty() { None } else { library.links().resolve(&link.target, source) }
}

/// The notes with links to `target`, itself apart, and how many each has.
// ponytail: it reads every note of the vault. The index has the links the app follows only: see `crate::links`.
pub(super) fn links_to(library: &Library, target: &VaultPath) -> Result<Vec<(VaultPath, usize)>, LibraryError> {
    let mut out = Vec::new();
    let names = library.links().names_of(target).map(|names| Names::new(&names));
    for note in library.vault().list(&VaultPath::root())? {
        if !note.is_note() || same(&note, target) {
            continue;
        }
        let count = |text: &str| {
            if names.as_ref().is_some_and(|names| !names.may_be_in(text)) {
                return 0;
            }
            let to = |l: &&FoundLink| leads_to(library, l, &note).is_some_and(|to| same(&to, target));
            find_links(text).iter().filter(to).count()
        };
        match library.vault().read(&note) {
            Ok(text) => out.extend(Some(count(&text)).filter(|n| *n > 0).map(|n| (note.clone(), n))),
            // Deleted since it was listed.
            Err(LibraryError::NotFound(_)) => {}
            // Not UTF-8: it cannot be edited, which only matters if it links there.
            Err(LibraryError::Invalid(_)) => {
                if count(&String::from_utf8_lossy(&library.vault().read_bytes(&note)?)) > 0 {
                    let why = tr(
                        "{} links to it and is not UTF-8 text: save it as UTF-8 first.",
                        "{} a un lien vers elle et n'est pas du texte UTF-8 : enregistrez-la d'abord en UTF-8.",
                    );
                    return Err(LibraryError::Invalid(why.replace("{}", note.as_str())));
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

/// The text of `source` with its links to `drop` leading to `keep`, and how many there were.
pub(super) fn repoint(
    library: &Library,
    text: &str,
    source: &VaultPath,
    drop: &VaultPath,
    keep: &VaultPath,
) -> Result<(String, usize), LibraryError> {
    let path = library.link_path(keep, source, false);
    let to = |l: &FoundLink| leads_to(library, l, source).filter(|to| same(to, drop)).map(|_| path.clone());
    let (new, count) = relink_note(text, source, to)?;
    if count > 0 {
        assert_linkable(&path)?;
    }
    Ok((new, count))
}

/// Asked before anything is written: with a `#` in its name a note cannot be linked to, and each link to the
/// one that goes would lead nowhere.
pub(super) fn assert_linkable(path: &str) -> Result<(), LibraryError> {
    if matches!(&find_links(&format!("[[{path}]]"))[..], [link] if link.target == path) {
        return Ok(());
    }
    let why = tr(
        "No link can lead to a note named {}: rename it first.",
        "Aucun lien ne peut mener à une note nommée {} : renommez-la d'abord.",
    );
    Err(LibraryError::Invalid(why.replace("{}", path)))
}

/// `links::relink` for the whole text of `source`. A name such as `O'Brien` can break the properties it is
/// written in, for one between single quotes: they are then written again as values.
pub(super) fn relink_note(
    text: &str,
    source: &VaultPath,
    to: impl Fn(&FoundLink) -> Option<String>,
) -> Result<(String, usize), LibraryError> {
    let (new, count) = relink(text, &to);
    let old = Properties::from(front::properties(text));
    if count == 0 || old.as_slice().is_empty() {
        return Ok((new, count));
    }
    // The lines of a property that holds others can only be changed where they are.
    let one = |s: &String| relink(s, &to).0;
    let value = |v: &PropertyValue| match v {
        PropertyValue::Text(s) => PropertyValue::Text(one(s)),
        PropertyValue::List(items) => PropertyValue::List(items.iter().map(one).collect()),
        other => other.clone(),
    };
    let wanted: Vec<_> = old.iter().map(|(name, v)| (name.to_string(), value(v))).collect();
    let wanted = Properties::from(wanted);
    if Properties::from(front::properties(&new)) == wanted {
        return Ok((new, count));
    }
    let nested = |(name, v): (&str, &PropertyValue)| wanted.get(name) != v && front::nested_lines(text, name).is_some();
    if old.iter().any(nested) {
        let why = tr(
            "A link in the properties of {} cannot be changed safely: change it by hand first.",
            "Un lien dans les propriétés de {} ne peut pas être modifié sans risque : modifiez-le d'abord à la main.",
        );
        return Err(LibraryError::Invalid(why.replace("{}", source.as_str())));
    }
    let (properties, body) = split_note(text);
    Ok((wanted.write(&old, properties)? + &relink(body, &to).0, count))
}
