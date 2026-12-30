//! What became of an item of the inbox, and how to tell the user.

use logic::{
    lang::{number, plural, tr},
    path::VaultPath,
};

use crate::pdf::PdfReadError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A web clip became this reference.
    Filed(VaultPath),
    /// A file, and the reference made for it from `source`.
    Created { note: VaultPath, file: VaultPath, source: String },
    /// A file of a reference that existed.
    Attached { note: VaultPath, file: VaultPath },

    // In all of the following the item stays where it is.
    /// This reference is for the same page.
    Duplicate(VaultPath),
    /// This file of the library has the same bytes.
    AlreadyFiled(VaultPath),
    /// A note without a web address.
    NoUrl,
    /// No server answered.
    Offline,
    /// The file is not whole: something may still be writing it.
    Incomplete,
    /// A PDF that needs its password, is damaged, or that nothing here can read.
    Unread(PdfReadError),
    /// It is no longer what was looked up.
    Changed,
    /// It is not there any more, not one the inbox files, or the automatic work is off.
    NotWaiting,
}

impl Outcome {
    /// The reference the item went to.
    pub fn note(&self) -> Option<&VaultPath> {
        match self {
            Outcome::Filed(note) | Outcome::Created { note, .. } | Outcome::Attached { note, .. } => Some(note),
            _ => None,
        }
    }

    /// It may succeed later without the file changing. For `Settling::finished`.
    pub fn is_worth_retrying(&self) -> bool {
        matches!(self, Outcome::Offline | Outcome::Changed)
    }

    /// What to tell the user of `item`, by the path it had; `None` when there is nothing to say.
    pub fn message(&self, item: &VaultPath) -> Option<String> {
        let item = item.name();
        let stays = tr("; left in the inbox", " ; laissé dans la boîte de réception");
        Some(match self {
            Outcome::Filed(note) => format!("{} {}", tr("Filed", "Classé :"), note.stem()),
            Outcome::Created { note, source, .. } => {
                format!("{} {} {} {source}", tr("Created", "Créé :"), note.stem(), tr("from", "à partir de"))
            }
            Outcome::Attached { note, .. } => {
                format!("{} {item} {} {}", tr("Attached", "Joint :"), tr("to existing", "à la référence"), note.stem())
            }
            Outcome::Duplicate(note) => {
                format!("{item} {} {}{stays}.", tr("matches existing", "correspond à la référence"), note.stem())
            }
            Outcome::AlreadyFiled(file) => {
                format!("{item} {} {file}{stays}.", tr("is already filed as", "est déjà classé :"))
            }
            Outcome::NoUrl => format!(
                "{} {item}{stays}. {}",
                tr("No web address in", "Aucune adresse web dans"),
                tr(
                    "Open it to add its address, then file it again.",
                    "Ouvrez-le pour ajouter son adresse, puis rangez-le de nouveau."
                )
            ),
            Outcome::Offline => format!(
                "{} {item}{stays}, {}.",
                tr("Couldn't reach the network for", "Réseau injoignable pour"),
                tr("to retry later", "à réessayer plus tard")
            ),
            Outcome::Incomplete => format!(
                "{item} {}{stays} {}.",
                tr(
                    "looks incomplete (still being copied or synced?)",
                    "semble incomplet (copie ou synchronisation en cours ?)"
                ),
                tr("until it is complete", "jusqu'à ce qu'il soit entier")
            ),
            Outcome::Unread(PdfReadError::Encrypted) => {
                format!("{item} {}{stays}.", tr("is password-protected", "est protégé par un mot de passe"))
            }
            Outcome::Unread(PdfReadError::Unreadable(why)) => {
                format!("{item} {} ({why}){stays}.", tr("couldn't be read as a PDF", "n'a pas pu être lu comme un PDF"))
            }
            Outcome::Changed => {
                format!("{item} {}{stays}.", tr("changed during its lookup", "a changé pendant sa recherche"))
            }
            Outcome::NotWaiting => return None,
        })
    }
}

/// How a round of the whole inbox went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    pub done: usize,
    pub total: usize,
}

impl Tally {
    pub fn message(&self) -> String {
        let Tally { done, total } = *self;
        if total == 0 {
            return tr("The inbox is empty.", "La boîte de réception est vide.").to_string();
        }
        let items = plural(
            total,
            ("inbox item", "élément de la boîte de réception"),
            ("inbox items", "éléments de la boîte de réception"),
        );
        format!("{} {} {} {} {items}.", tr("Processed", "Traité :"), number(done), tr("of", "sur"), number(total))
    }
}
