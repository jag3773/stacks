use std::collections::BTreeMap;

use logic::path::VaultPath;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Automatic,
    Asked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Created,
    Changed,
    Removed,
}

const INBOX_MS: u64 = 750;
const NOTE_MS: u64 = 2000;
const START_MS: u64 = 5000;
const RETRY_MS: u64 = 60_000;
const LONGEST_RETRY: u32 = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub path: VaultPath,
    pub tries: u32,
}

#[derive(Default)]
struct State {
    due: Option<u64>,
    working: bool,
    left: bool,
    tries: u32,
}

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

    pub fn changed(&mut self, path: &VaultPath, now_ms: u64) {
        self.wait_until(path, now_ms.saturating_add(self.delay_ms));
    }

    pub(crate) fn found_at_start(&mut self, path: &VaultPath, now_ms: u64) {
        self.wait_until(path, now_ms.saturating_add(START_MS));
    }

    fn wait_until(&mut self, path: &VaultPath, due: u64) {
        let state = self.files.entry(path.clone()).or_default();
        (state.due, state.left, state.tries) = (Some(due), false, 0);
    }

    pub fn forget(&mut self, path: &VaultPath) {
        match self.files.get_mut(path) {
            Some(state) if state.working => (state.due, state.left) = (None, true),
            _ => _ = self.files.remove(path),
        }
    }

    pub fn is_arriving(&self, path: &VaultPath) -> bool {
        self.files.get(path).is_some_and(|state| !state.working && state.tries == 0)
    }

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

    pub fn next_due(&self) -> Option<u64> {
        self.files.values().filter(|state| !state.working).filter_map(|state| state.due).min()
    }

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
