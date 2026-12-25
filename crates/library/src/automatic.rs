//! What the app does without being asked, and when. The library has no timer: the app tells a `Settling`
//! what its watcher saw, asks it what is due, and reports when that is done. Times are milliseconds of any
//! clock that only goes forward.

use std::collections::BTreeMap;

use logic::path::VaultPath;

/// Who wants the work done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The program itself. Whether it still may is checked before the work and again before writing.
    Automatic,
    /// The user, by a command.
    Asked,
}

/// What the watcher saw. A rename is `Removed` for the old path and `Created` for the new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Created,
    Changed,
    Removed,
}

/// How long a file of the inbox stays unchanged before it is processed: a clipper, a copy or a sync may
/// still be writing it.
const INBOX_MS: u64 = 750;
/// The same for a note whose properties are being typed.
const NOTE_MS: u64 = 2000;
/// How long the files found at the start wait, for a sync to bring the others in first.
const START_MS: u64 = 5000;
/// The wait after a first failure of the network. It doubles each time, up to 32 minutes.
const RETRY_MS: u64 = 60_000;
const LONGEST_RETRY: u32 = 5;

/// A file to work on now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub path: VaultPath,
    /// How many times it was tried since it last changed. Above zero, a failure was already told to the user.
    pub tries: u32,
}

#[derive(Default)]
struct State {
    /// Nothing while the file is worked on, unless it changed since.
    due: Option<u64>,
    working: bool,
    /// It left while it was worked on.
    left: bool,
    tries: u32,
}

/// Files that wait until they stop changing. Each is given out once, and not again before `finished`. It
/// holds no more than one entry for each file of the folder it is for.
pub struct Settling {
    delay_ms: u64,
    files: BTreeMap<VaultPath, State>,
}

impl Settling {
    pub fn inbox() -> Settling {
        Settling { delay_ms: INBOX_MS, files: BTreeMap::new() }
    }

    pub fn notes() -> Settling {
        Settling { delay_ms: NOTE_MS, files: BTreeMap::new() }
    }

    /// The file changed: its wait starts again.
    pub fn changed(&mut self, path: &VaultPath, now_ms: u64) {
        self.wait_until(path, now_ms.saturating_add(self.delay_ms));
    }

    /// The file was there when the app started.
    pub(crate) fn found_at_start(&mut self, path: &VaultPath, now_ms: u64) {
        self.wait_until(path, now_ms.saturating_add(START_MS));
    }

    fn wait_until(&mut self, path: &VaultPath, due: u64) {
        let state = self.files.entry(path.clone()).or_default();
        (state.due, state.left, state.tries) = (Some(due), false, 0);
    }

    /// The file is gone, or no longer to be worked on.
    pub fn forget(&mut self, path: &VaultPath) {
        match self.files.get_mut(path) {
            Some(state) if state.working => (state.due, state.left) = (None, true),
            _ => _ = self.files.remove(path),
        }
    }

    /// The file waits for its first try.
    pub fn is_arriving(&self, path: &VaultPath) -> bool {
        self.files.get(path).is_some_and(|state| !state.working && state.tries == 0)
    }

    /// The files whose wait is over, in path order. Call `finished` for each one, whatever came of it.
    pub fn due(&mut self, now_ms: u64) -> Vec<Due> {
        let ready = |state: &State| !state.working && state.due.is_some_and(|due| due <= now_ms);
        let ready = self.files.iter_mut().filter(|(_, state)| ready(state));
        ready
            .map(|(path, state)| {
                (state.due, state.working) = (None, true);
                Due { path: path.clone(), tries: state.tries }
            })
            .collect()
    }

    /// When to ask `due` again. A change or the end of a work can bring it forward.
    pub fn next_due(&self) -> Option<u64> {
        self.files.values().filter(|state| !state.working).filter_map(|state| state.due).min()
    }

    /// The work on a file ended. One that changed meanwhile settles again; one to `retry` comes back later,
    /// unless it left during the work.
    pub fn finished(&mut self, path: &VaultPath, now_ms: u64, retry: bool) {
        let delay = self.delay_ms;
        let Some(state) = self.files.get_mut(path) else { return };
        state.working = false;
        if let Some(due) = &mut state.due {
            *due = (*due).max(now_ms.saturating_add(delay));
        } else if retry && !state.left {
            state.due = Some(now_ms.saturating_add(RETRY_MS << state.tries.min(LONGEST_RETRY)));
            state.tries += 1;
        } else {
            self.files.remove(path);
        }
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}
