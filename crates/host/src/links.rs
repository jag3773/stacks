//! Links, answered by the index.

use std::sync::Arc;

use library::library::LinkResolver;
use logic::path::VaultPath;

use crate::VaultIndex;

pub struct IndexLinks(Arc<VaultIndex>);

impl IndexLinks {
    pub fn new(index: Arc<VaultIndex>) -> IndexLinks {
        IndexLinks(index)
    }
}

impl LinkResolver for IndexLinks {
    fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath> {
        self.0.read(|index| index.resolve(link, from))
    }

    fn shares_name(&self, file: &VaultPath) -> bool {
        let same = self.0.read(|index| index.called(file.name()));
        same.iter().any(|other| other.fold_key() != file.fold_key())
    }
}
