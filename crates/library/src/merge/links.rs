//! The links to the note that goes, pointed at the one that stays.

use logic::{
    front::{self, PropertyValue},
    lang::tr,
    path::VaultPath,
};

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
// ponytail: it reads every note of the vault; ask the index for its links if that is slow on a large one.
pub(super) fn links_to(library: &Library, target: &VaultPath) -> Result<Vec<(VaultPath, usize)>, LibraryError> {
    let mut out = Vec::new();
    for note in library.vault().list(&VaultPath::root())? {
        if !note.is_note() || same(&note, target) {
            continue;
        }
        let count = |text: &str| {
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
    relink_note(text, |l| leads_to(library, l, source).filter(|to| same(to, drop)).map(|_| path.clone()))
}

/// `links::relink` for a whole note. A name such as `O'Brien` can break the properties it is written in, for
/// one between single quotes: they are then written again as values.
pub(super) fn relink_note(
    text: &str,
    to: impl Fn(&FoundLink) -> Option<String>,
) -> Result<(String, usize), LibraryError> {
    let (new, count) = relink(text, &to);
    let old = Properties::from(front::properties(text));
    if count == 0 || old.as_slice().is_empty() {
        return Ok((new, count));
    }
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
    let (properties, body) = split_note(text);
    Ok((wanted.write(&old, properties)? + &relink(body, &to).0, count))
}
