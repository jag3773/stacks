//! What a synced folder must not hold, and where this computer keeps what it remembers of it.

use std::path::{Path, PathBuf};

use logic::lang::tr;
use platform::config;
use sync::{FolderError, SyncError, bucket::s3::Place};

use super::FOLDER;
use crate::SavedState;

/// Where this folder's state is. Refused if that is inside the folder itself, or if the keys and the settings of sync
/// are: another device would receive them, and take itself for this one.
pub(super) fn state_place(root: &Path) -> Result<PathBuf, SyncError> {
    if !root.is_dir() {
        return Err(FolderError::Gone.into());
    }
    let (ours, cache) = (config::path(config::File::Config), config::cache_dir());
    for place in [ours.parent().unwrap_or(&ours), &cache] {
        if is_inside(place, root) {
            let text = tr(
                "this folder holds what Stacks keeps for this computer alone, its keys among it. Sync a folder that does not, rather than",
                "ce dossier contient ce que Stacks garde pour cet ordinateur seul, dont ses clés. Synchronisez un dossier qui ne le contient pas, plutôt que",
            );
            return Err(SyncError::Refused(format!("{text} {}", root.display())));
        }
    }
    SavedState::place(root).map_err(SyncError::State)
}

/// Through links too. What is not there yet is judged by the closest folder that is.
fn is_inside(place: &Path, folder: &Path) -> bool {
    let real =
        |path: &Path| path.ancestors().find_map(|at| Some(at.canonicalize().ok()?.join(path.strip_prefix(at).ok()?)));
    real(place).zip(real(folder)).is_some_and(|(place, folder)| place.starts_with(folder))
}

/// A bucket in the vault would be synced into itself, without end.
pub(super) fn apart(root: &Path, place: &Place) -> Result<(), SyncError> {
    match place.endpoint.strip_prefix(FOLDER) {
        Some(bucket) if is_inside(Path::new(bucket), root) => Err(SyncError::Refused(
            tr("the bucket's folder is inside the vault", "le dossier du bucket est dans le coffre").into(),
        )),
        _ => Ok(()),
    }
}

/// Of the disks plugged in the vault, next to its state.
pub(super) fn disks(state: &Path) -> PathBuf {
    state.with_file_name("sync.disks")
}

pub(super) fn forget_state(root: &Path) -> Result<(), SyncError> {
    let state = state_place(root)?;
    config::remove_database(&disks(&state)).map_err(|e| SyncError::State(e.to_string()))?;
    SavedState::forget(&state).map_err(SyncError::State)
}
