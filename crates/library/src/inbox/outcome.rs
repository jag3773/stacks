use logic::{
    lang::{number, plural, tr},
    path::VaultPath,
};

use crate::pdf::PdfReadError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Filed(VaultPath),
    Created { note: VaultPath, file: VaultPath, source: String },
    Attached { note: VaultPath, file: VaultPath },

    Duplicate(VaultPath),
    AlreadyFiled(VaultPath),
    NoUrl,
    Offline,
    Incomplete,
    Unread(PdfReadError),
    Changed,
    NotWaiting,
}

impl Outcome {
    pub fn note(&self) -> Option<&VaultPath> {
        match self {
            Outcome::Filed(note) | Outcome::Created { note, .. } | Outcome::Attached { note, .. } => Some(note),
            _ => None,
        }
    }

    pub fn is_worth_retrying(&self) -> bool {
        matches!(self, Outcome::Offline | Outcome::Changed)
    }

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
