//! The disk refuses at each single step of a merge, in turn, once or from there on. Nothing may be lost,
//! and the same merge done again must end as if nothing had happened.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::SeqCst},
};

use library::{
    library::Library,
    merge::{MergeOutcome, MergePlan, merge, plan_merge},
    settings::Settings,
    traits::{LibraryError, VaultAccess},
};
use logic::path::VaultPath;

use super::{library_over, *};

/// A disk that counts what it is asked, and refuses from one request to another.
#[derive(Default)]
struct Failing {
    disk: MemoryVault,
    asked: AtomicUsize,
    from: AtomicUsize,
    to: AtomicUsize,
}

impl Failing {
    fn step(&self) -> Result<(), LibraryError> {
        let n = self.asked.fetch_add(1, SeqCst);
        let refused = (self.from.load(SeqCst)..self.to.load(SeqCst)).contains(&n);
        if refused { Err(LibraryError::Io(format!("refused {n}"))) } else { Ok(()) }
    }

    fn refuse(&self, from: usize, to: usize) {
        self.asked.store(0, SeqCst);
        self.from.store(from, SeqCst);
        self.to.store(to, SeqCst);
    }
}

impl VaultAccess for Failing {
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError> {
        self.step().and_then(|()| self.disk.read(p))
    }
    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError> {
        self.step().and_then(|()| self.disk.read_bytes(p))
    }
    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError> {
        self.step().and_then(|()| self.disk.write(p, text))
    }
    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        self.step().and_then(|()| self.disk.write_bytes(p, bytes))
    }
    fn replace(&self, p: &VaultPath, was: &[u8], bytes: &[u8]) -> Result<(), LibraryError> {
        self.step().and_then(|()| self.disk.replace(p, was, bytes))
    }
    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        self.step().and_then(|()| self.disk.create(p, bytes))
    }
    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        self.step().and_then(|()| self.disk.rename(from, to))
    }
    fn rename_and_relink(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        self.step().and_then(|()| self.disk.rename_and_relink(from, to))
    }
    fn trash(&self, p: &VaultPath) -> Result<(), LibraryError> {
        self.step().and_then(|()| self.disk.trash(p))
    }
    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError> {
        self.step().and_then(|()| self.disk.list(folder))
    }
    fn exists(&self, p: &VaultPath) -> bool {
        self.disk.exists(p)
    }
    fn modified_ms(&self, p: &VaultPath) -> Option<u64> {
        self.disk.modified_ms(p)
    }
}

const KEEP: &str = "References/a.md";
const DROPS: [&str; 2] = ["References/b.md", "References/c.md"];
const FILES: [(&str, &str); 6] = [
    (KEEP, "---\ncitekey: a\ntags: [x]\n---\nMine, see [[b]].\n"),
    (
        DROPS[0],
        "---\ncitekey: b\ntags: [y]\npublisher: P\nsync:\n  id: 1\n---\n## Notes\n\nFrom b, see [[b#Notes]] and [[c]].\n",
    ),
    (
        DROPS[1],
        "---\ncitekey: c\nplace: Q\n---\nFrom c, see [[b]].\n\n<!-- stacks:annotations:start -->\n> [!quote] Marked\n<!-- stacks:annotations:end -->\n",
    ),
    ("one.md", "[[b]] and [[c]]\n"),
    ("two.md", "---\nrelated: \"[[b]]\"\n---\n[c](References/c.md)\n"),
    ("three.md", "Nothing.\n"),
];
/// What must be somewhere in the notes at every moment.
const PRECIOUS: [&str; 9] =
    ["Mine, see", "From b, see", "From c, see", "publisher: P", "id: 1", "place: Q", "> [!quote] Marked", "x", "y"];

fn start() -> (Arc<Failing>, Library) {
    let vault = Arc::new(Failing { disk: MemoryVault::with(&FILES), ..Failing::default() });
    (vault.clone(), library_over(vault, Settings::default()))
}

fn plans(library: &Library, vault: &Failing) -> Vec<MergePlan> {
    let left = DROPS.iter().filter(|drop| vault.disk.text(drop).is_some());
    left.map(|drop| plan_merge(library, &path(KEEP), &path(drop)).unwrap()).collect()
}

fn go(library: &Library, plans: &[MergePlan]) -> MergeOutcome {
    run(async { merge(&library.exclusive().await.unwrap(), plans) })
}

fn everything(vault: &Failing) -> Vec<(String, String)> {
    vault.disk.paths().into_iter().map(|p| (p.clone(), vault.disk.text(&p).unwrap())).collect()
}

/// No link leads to a note that is gone.
fn assert_no_link_is_lost(vault: &Failing, step: usize) {
    for (p, text) in everything(vault) {
        for link in library::links::find_links(&text) {
            let name = link.target.trim_end_matches(".md").rsplit('/').next().unwrap().to_string();
            let found = vault.disk.paths().iter().any(|p| p.ends_with(&format!("/{name}.md")));
            assert!(found, "step {step}: {p} links to {}", link.target);
        }
    }
}

#[test]
fn a_merge_that_fails_at_any_step_loses_nothing_and_ends_the_same_once_done_again() {
    let (vault, library) = start();
    let all = plans(&library, &vault);
    vault.refuse(0, 0);
    let done = go(&library, &all);
    assert_eq!((done.merged, done.stopped), (2, None));
    let (steps, wanted) = (vault.asked.load(SeqCst), everything(&vault));
    assert_eq!(vault.disk.trashed(), DROPS);
    assert!(steps > 20, "{steps} steps");

    for from_there_on in [false, true] {
        for step in 0..steps {
            let (vault, library) = start();
            let all = plans(&library, &vault);
            vault.refuse(step, if from_there_on { usize::MAX } else { step + 1 });
            let r = go(&library, &all);
            // `VaultLinks` lists the files for each link and says nothing of a refusal: the merge must then
            // have found the link by itself.
            let why = r.stopped.as_ref().map(ToString::to_string).unwrap_or_default();
            assert_eq!(why.contains("refused"), r.merged < DROPS.len(), "step {step}: {why}");
            let notes: String = everything(&vault).into_iter().map(|(_, text)| text).collect();
            assert!(PRECIOUS.iter().all(|p| notes.contains(p)), "step {step}: {notes}");
            assert_eq!(vault.disk.trashed().len(), r.merged, "step {step}");
            assert_no_link_is_lost(&vault, step);
            // What was already done is said, as soon as something is.
            let changed = vault.disk.log().iter().filter(|(op, _)| *op == Op::Write).count() > 0;
            if changed && r.merged == 0 {
                assert!(why.contains("a contient déjà tout"), "step {step}: {why}");
            }

            vault.refuse(0, 0);
            let again = go(&library, &plans(&library, &vault));
            assert_eq!(again.stopped, None, "step {step}");
            assert_eq!(everything(&vault), wanted, "step {step}");
        }
    }
}

#[test]
fn a_library_stopped_during_a_merge_writes_nothing_more() {
    let (vault, library) = start();
    let all = plans(&library, &vault);
    run(async {
        let turn = library.exclusive().await.unwrap();
        library.cancel();
        let r = merge(&turn, &all);
        assert_eq!((r.merged, r.stopped), (0, Some(LibraryError::Cancelled)));
    });
    assert!(vault.disk.log().is_empty());
}
