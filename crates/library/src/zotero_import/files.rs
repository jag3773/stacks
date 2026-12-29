//! Finding the attachments of an import among the files of the vault.

use std::collections::{HashMap, HashSet};

use logic::path::VaultPath;

use crate::{
    js::{decode_uri, re},
    library::Library,
    traits::LibraryError,
};

/// The files of the vault as they are when the import is planned.
pub(crate) struct Files<'a> {
    library: &'a Library,
    paths: HashSet<VaultPath>,
    by_name: HashMap<String, Vec<VaultPath>>,
}

impl<'a> Files<'a> {
    pub fn of(library: &'a Library) -> Result<Files<'a>, LibraryError> {
        let all = library.vault().list(&VaultPath::root())?;
        let mut by_name: HashMap<String, Vec<VaultPath>> = HashMap::new();
        for path in &all {
            by_name.entry(path.name().to_string()).or_default().push(path.clone());
        }
        Ok(Files { library, paths: all.into_iter().collect(), by_name })
    }

    /// The file of the vault an attachment is: at its path from the folder `base`, never outside the vault,
    /// else by its name.
    pub fn find(&self, path: &str, base: &VaultPath) -> Option<VaultPath> {
        let path = re!("(?i)^file://").replace(path, "");
        let path = decode_uri(&path).unwrap_or_else(|| path.into_owned());
        if !re!(r"(?i)^([a-z]:)?[\\/]|^[a-z]+:").is_match(&path) {
            let found = inside(base, &path).and_then(|path| self.paths.get(&path));
            if found.is_some() {
                return found.cloned();
            }
        }
        if re!("(?i)^https?:").is_match(&path) { None } else { self.named(file_name(&path)) }
    }

    /// The file a link with this name alone reaches.
    pub fn named(&self, name: &str) -> Option<VaultPath> {
        let name = VaultPath::new(name).ok().filter(|name| !name.is_root())?;
        match self.by_name.get(name.name())?.as_slice() {
            [one] => Some(one.clone()),
            several => {
                let found = self.library.links().resolve(name.name(), &VaultPath::root());
                found.filter(|found| several.contains(found)).or_else(|| several.first().cloned())
            }
        }
    }
}

/// The last part of a path of any system.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// A relative path followed from a folder; `None` when it leaves the vault.
fn inside(base: &VaultPath, path: &str) -> Option<VaultPath> {
    let mut parts: Vec<&str> = base.as_str().split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()?),
            part => parts.push(part),
        }
    }
    VaultPath::new(&parts.join("/")).ok().filter(|path| !path.is_root())
}
