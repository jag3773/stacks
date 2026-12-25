//! The citations of a vault: which sources a note, a folder, a base or a draft stands for, and their
//! citation or bibliography in the style of the settings.

#[cfg(feature = "citeproc")]
mod format;
mod insert;
mod list;
mod scope;
mod vault;

use std::collections::HashSet;

use logic::lang::{number, plural, tr};

#[cfg(feature = "citeproc")]
pub use format::Citations;
pub use insert::{Insertion, insertion};
pub use list::{without_bibliography, write_bibliography};
pub use scope::{Scope, base_scope, cited_by, folder_scope, picker_refs};
pub use vault::{library_sources, scope_of, scope_of_all};

use crate::{
    bibliography::BibSource,
    citation::{CslItem, note_to_csl},
    csl::{CslError, Formatted, incomplete},
    properties::PropertyNames,
    traits::LibraryError,
};

impl From<CslError> for LibraryError {
    fn from(e: CslError) -> Self {
        LibraryError::Invalid(e.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Citation,
    Bibliography,
}

/// The records of some notes, one for each citekey, and the notes that have none.
pub fn records(sources: &[BibSource], names: &PropertyNames) -> (Vec<CslItem>, Vec<String>) {
    let (mut items, mut skipped, mut seen) = (Vec::new(), Vec::new(), HashSet::new());
    for source in sources {
        match note_to_csl(&source.properties, names) {
            Some(item) if seen.insert(item.id.clone()) => items.push(item),
            Some(_) => {}
            None => skipped.push(source.path.stem().to_string()),
        }
    }
    (items, skipped)
}

/// A formatted citation or bibliography, and what there is to say about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub kind: Kind,
    pub formatted: Formatted,
    pub items: Vec<CslItem>,
    /// Notes without a citekey.
    pub skipped: Vec<String>,
    /// Citekeys that are not in the library.
    pub missing: Vec<String>,
    /// The title of the style.
    pub style: String,
}

/// The first three of a list, then how many more there are.
fn list(items: &[String]) -> String {
    let more = items.len().saturating_sub(3);
    let shown = items[..items.len() - more].join("; ");
    if more == 0 { shown } else { format!("{shown} {} {} {}", tr("and", "et"), number(more), tr("more", "de plus")) }
}

impl Copied {
    /// What was copied, in which style, and what was left out or lacks something.
    pub fn message(&self) -> String {
        let n = self.items.len();
        let copied = match self.kind {
            Kind::Citation => tr("copied citation", "citation copiée").to_string(),
            Kind::Bibliography => format!(
                "{} {} {}",
                tr("copied bibliography of", "bibliographie copiée :"),
                number(n),
                plural(n, ("reference", "référence"), ("references", "références"))
            ),
        };
        let notes = [
            (tr("Not in your library:", "Absentes de votre bibliothèque :"), &self.missing),
            (tr("No citekey:", "Sans clé de citation :"), &self.skipped),
            (tr("Incomplete:", "Incomplètes :"), &incomplete(&self.items)),
        ];
        let notes = notes.into_iter().filter(|(_, what)| !what.is_empty());
        let notes: String = notes.map(|(label, what)| format!(" {label} {}.", list(what))).collect();
        format!("{copied} ({}).{notes}", self.style)
    }
}
