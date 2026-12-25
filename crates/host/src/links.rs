//! Links, answered by the index.

use std::{sync::Arc, time::Instant};

use library::library::LinkResolver;
use logic::{markdown::WikiLink, path::VaultPath};

use crate::VaultIndex;

pub struct IndexLinks(Arc<VaultIndex>);

impl IndexLinks {
    pub fn new(index: Arc<VaultIndex>) -> IndexLinks {
        IndexLinks(index)
    }
}

impl IndexLinks {
    /// A whole path that goes through a symbolic link to another folder of the vault. The index knows the file by
    /// its own folder only.
    fn through_a_folder_link(&self, link: &str, from: &VaultPath) -> Option<VaultPath> {
        let vault = self.0.vault();
        let inner = link.trim().trim_start_matches("[[").trim_end_matches("]]");
        let target = VaultPath::new(WikiLink::parse(inner).target()).ok()?;
        let real = vault.absolute(&target).canonicalize().ok()?;
        let own = VaultPath::new(real.strip_prefix(vault.root().canonicalize().ok()?).ok()?.to_str()?).ok()?;
        if own == target || own.is_root() { None } else { self.0.read(|index| index.resolve(own.as_str(), from)) }
    }
}

impl LinkResolver for IndexLinks {
    fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath> {
        let asked = Instant::now();
        let ask = || self.0.read(|index| index.resolve(link, from));
        let is_there = |p: &VaultPath| self.0.vault().absolute(p).symlink_metadata().is_ok();
        // Told of nothing there, a merge would leave the link, and a note get a second PDF: another program may
        // have written the file, or renamed it, a moment ago.
        ask()
            .filter(is_there)
            .or_else(|| self.through_a_folder_link(link, from))
            .or_else(|| if self.0.look_again(asked) { ask() } else { None })
    }

    fn shares_name(&self, file: &VaultPath) -> bool {
        let same = self.0.read(|index| index.called(file.name()));
        same.iter().any(|other| other.fold_key() != file.fold_key())
    }
}
