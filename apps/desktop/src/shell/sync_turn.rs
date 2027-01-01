//! Who may work on a synced folder: one at a time in this program, and nobody starts its sync while it is being set up,
//! left, or given another key.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::*;

/// How often a folder in use is asked for again.
const ASK: Duration = Duration::from_millis(100);

/// Work that ends in another state of the folder's sync. It may outlive the vault being open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Claim {
    SettingUp,
    Leaving,
    Rekeying,
}

impl Claim {
    pub(super) fn text(self) -> &'static str {
        match self {
            Claim::SettingUp => tr("Setting up…", "Configuration…"),
            Claim::Leaving => tr("Stopping…", "Arrêt…"),
            Claim::Rekeying => tr("Changing the access key…", "Changement de la clé d'accès…"),
        }
    }
}

struct Desk {
    /// The folders being synced, until the last file of each is in place.
    held: Vec<PathBuf>,
    claims: Vec<(PathBuf, Claim)>,
}

static DESK: Mutex<Desk> = Mutex::new(Desk { held: Vec::new(), claims: Vec::new() });

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One name for a folder, whatever way leads to it.
pub(super) fn real(root: &Path) -> PathBuf {
    fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

/// The right to work on a folder.
pub(super) struct Turn(PathBuf);

impl Turn {
    pub(super) fn take(root: &Path) -> Option<Turn> {
        let mut desk = desk();
        if desk.held.iter().any(|held| held == root) {
            return None;
        }
        desk.held.push(root.to_path_buf());
        Some(Turn(root.to_path_buf()))
    }

    /// Waits for the one before, which may be inside a request that no network answers. No thread is held meanwhile,
    /// and dropping the task gives up.
    pub(super) async fn wait(root: &Path, cx: &mut gpui::AsyncApp) -> Turn {
        let root = real(root);
        loop {
            if let Some(turn) = Turn::take(&root) {
                return turn;
            }
            cx.background_executor().timer(ASK).await;
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        desk().held.retain(|held| *held != self.0);
    }
}

/// Until it is dropped, `Shell::start_stacks` leaves the folder alone. Who drops it opens the sync again.
pub(super) struct Claimed(PathBuf);

impl Claimed {
    /// `None`: another claim is on the folder.
    pub(super) fn new(root: &Path, claim: Claim) -> Option<Claimed> {
        let root = real(root);
        let mut desk = desk();
        if desk.claims.iter().any(|(path, _)| *path == root) {
            return None;
        }
        desk.claims.push((root.clone(), claim));
        Some(Claimed(root))
    }
}

impl Drop for Claimed {
    fn drop(&mut self) {
        desk().claims.retain(|(path, _)| *path != self.0);
    }
}

/// What is under way in a folder.
pub(super) fn claim_on(root: &Path) -> Option<Claim> {
    // Asked at each drawing: the disk is not, most of the time.
    if desk().claims.is_empty() {
        return None;
    }
    let root = real(root);
    desk().claims.iter().find(|(path, _)| *path == root).map(|(_, claim)| *claim)
}

impl Shell {
    /// What is under way in this vault and ends in another state of its sync.
    pub(super) fn claimed(&self) -> Option<Claim> {
        self.vault.as_deref().and_then(claim_on)
    }

    /// The same, said to the user: nothing else starts.
    pub(super) fn say_claimed(&mut self, cx: &mut Context<Self>) -> bool {
        let claim = self.claimed();
        if let Some(claim) = claim {
            self.say(Tone::Info, logic::lang::colon("Stacks Sync", claim.text()), cx);
        }
        claim.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_one_turn_and_one_claim_at_a_time() {
        let lab = platform::scratch::TempDir::new("sync-turn");
        let (one, two) = (real(&lab.join("un")), real(&lab.join("deux")));
        let turn = Turn::take(&one).unwrap();
        assert!(Turn::take(&one).is_none() && Turn::take(&two).is_some());
        drop(turn);
        assert!(Turn::take(&one).is_some());
        let claimed = Claimed::new(&one, Claim::Leaving).unwrap();
        assert!(Claimed::new(&one, Claim::SettingUp).is_none());
        assert_eq!((claim_on(&one), claim_on(&two)), (Some(Claim::Leaving), None));
        drop(claimed);
        assert_eq!(claim_on(&one), None);
    }
}
