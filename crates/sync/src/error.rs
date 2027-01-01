//! Why something did not happen. In every case the vault, the state and the bucket are valid, and the same step can
//! be tried again.

use std::fmt;

use logic::{lang::tr, path::VaultPath};

/// What the bucket, or the way to it, answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BucketError {
    /// No network, or the server cannot be reached.
    Offline(String),
    Timeout,
    /// The server asks to slow down, or fails for now.
    Busy(String),
    /// The token is wrong, was revoked, or may not do this.
    Refused(String),
    /// The server and this computer do not agree on the time: signatures are refused.
    Clock,
    /// No bucket has this name.
    NoBucket,
    /// The object is larger than the caller takes.
    TooLarge,
    /// The server does not offer a post-quantum key exchange, and the settings want nothing less.
    Classical,
    Other(String),
}

impl BucketError {
    /// Worth trying again in a moment, with nothing changed.
    pub fn passes(&self) -> bool {
        matches!(self, BucketError::Offline(_) | BucketError::Timeout | BucketError::Busy(_))
    }
}

impl fmt::Display for BucketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            BucketError::Timeout => tr("the bucket did not answer in time", "le bucket n'a pas répondu à temps"),
            BucketError::Clock => tr(
                "the bucket refuses this computer's time: check its clock",
                "le bucket refuse l'heure de cet ordinateur : vérifiez son horloge",
            ),
            BucketError::NoBucket => tr("no bucket has this name", "aucun bucket ne porte ce nom"),
            BucketError::TooLarge => tr("an object is larger than expected", "un objet est plus gros que prévu"),
            BucketError::Classical => tr(
                "the server offers no post-quantum key exchange",
                "le serveur ne propose pas d'échange de clés post-quantique",
            ),
            BucketError::Refused(why) => {
                let text = tr("the bucket refused the access key", "le bucket a refusé la clé d'accès");
                return write!(f, "{text}: {why}");
            }
            BucketError::Offline(why) | BucketError::Busy(why) | BucketError::Other(why) => why,
        };
        f.write_str(text)
    }
}

impl std::error::Error for BucketError {}

/// What the vault's folder refused. Nothing was overwritten in any of these cases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderError {
    /// The file is not the one expected any more: it will be looked at again.
    Changed(VaultPath),
    /// Another file has this name, perhaps in other letters.
    Taken(VaultPath),
    NotFound(VaultPath),
    /// This disk cannot hold a file with this name.
    CannotHold(VaultPath),
    /// The vault's folder itself is not there: its disk is not plugged in, perhaps.
    Gone,
    Io(VaultPath, String),
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FolderError::Changed(p) => write!(f, "{p} {}", tr("changed meanwhile", "a changé entre-temps")),
            FolderError::Taken(p) => write!(f, "{p} {}", tr("already exists", "existe déjà")),
            FolderError::NotFound(p) => write!(f, "{p} {}", tr("does not exist", "n'existe pas")),
            FolderError::CannotHold(p) => {
                write!(f, "{p} {}", tr("has a name this disk cannot hold", "a un nom que ce disque ne peut pas porter"))
            }
            FolderError::Gone => f.write_str(tr("the vault's folder is not there", "le dossier du coffre est absent")),
            FolderError::Io(p, why) => write!(f, "{p}: {why}"),
        }
    }
}

impl std::error::Error for FolderError {}

/// Why a pass stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    Bucket(BucketError),
    Folder(FolderError),
    /// The state could not be read or written.
    State(String),
    /// What was asked cannot be done with this folder. For the user, as it is.
    Refused(String),
    /// Another program of this computer syncs the folder now.
    InUse,
    /// The keys could not be read or written.
    Keys(String),
    /// An object is not what its place in the bucket says: damaged, or written by someone without the keys.
    Damaged(String),
    /// A newer version of the program wrote this.
    TooNew,
    /// The log is not the one this device has read: the bucket was emptied or put back to an older state.
    WentBack,
    /// This device was taken off the vault.
    Revoked,
    /// Far more files disappeared from the folder than a person deletes: nothing is sent until they say so.
    ManyDeletions(usize),
    /// A pairing code was used already, is too old, or is not one.
    Pairing(&'static str),
    /// The caller asked to stop.
    Stopped,
}

impl From<BucketError> for SyncError {
    fn from(e: BucketError) -> Self {
        SyncError::Bucket(e)
    }
}

impl From<FolderError> for SyncError {
    fn from(e: FolderError) -> Self {
        SyncError::Folder(e)
    }
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            SyncError::Bucket(e) => return e.fmt(f),
            SyncError::Folder(e) => return e.fmt(f),
            SyncError::State(why) => {
                return write!(f, "{}: {why}", tr("the sync state", "l'état de la synchronisation"));
            }
            SyncError::Refused(why) => why,
            SyncError::InUse => {
                tr("another program is syncing this folder", "un autre programme synchronise ce dossier")
            }
            SyncError::Keys(why) => return write!(f, "{}: {why}", tr("the sync keys", "les clés de synchronisation")),
            SyncError::Damaged(what) => {
                let text = tr("an object of the bucket is damaged", "un objet du bucket est abîmé");
                return write!(f, "{text}: {what}");
            }
            SyncError::ManyDeletions(n) => {
                let text = tr(
                    "files are missing from the vault's folder. Nothing was deleted elsewhere: confirm if you meant it",
                    "fichiers ont disparu du dossier du coffre. Rien n'a été supprimé ailleurs : confirmez si c'est voulu",
                );
                return write!(f, "{n} {text}");
            }
            SyncError::TooNew => tr(
                "a newer version of Stacks wrote in this vault: update this one",
                "une version plus récente de Stacks a écrit dans ce coffre : mettez celle-ci à jour",
            ),
            SyncError::WentBack => tr(
                "the bucket was emptied or put back to an older state: nothing was changed here",
                "le bucket a été vidé ou remis dans un état antérieur : rien n'a été changé ici",
            ),
            SyncError::Revoked => tr("this device was taken off the vault", "cet appareil a été retiré du coffre"),
            SyncError::Pairing(why) => why,
            SyncError::Stopped => tr("the sync was stopped", "la synchronisation a été arrêtée"),
        };
        f.write_str(text)
    }
}

impl std::error::Error for SyncError {}
