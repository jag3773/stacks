//! The index the lists, the library and the other copies of the app share, and the library over it.

use super::*;
use ::library::{settings::SETTINGS_PATH, traits::VaultAccess};
use host::{IndexedVault, VaultIndex};
use store::VaultPath;

type Cx = gpui::VisualTestContext;

fn place(p: &str) -> VaultPath {
    VaultPath::new(p).unwrap()
}

fn index(shell: &Entity<Shell>, cx: &mut Cx) -> Arc<VaultIndex> {
    shell.read_with(cx, |s, _| s.indexing.index.clone().unwrap())
}

fn names(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<String> {
    let mut names = shell.read_with(cx, |s, _| s.notes.iter().map(|n| n.name.clone()).collect::<Vec<_>>());
    names.sort();
    names
}

/// The database was damaged while the app was closed: the launch makes it again, and the panels, which read it by a
/// connection of their own, have their answers.
#[gpui::test]
fn a_damaged_index_mends_itself(cx: &mut TestAppContext) {
    let root = TempDir::new("damaged-index");
    let _config = isolated_config(&root);
    for n in 0..300 {
        fs::write(root.join(format!("n{n}.md")), format!("[[n{}]] {}\n", (n + 1) % 300, "mot ".repeat(40))).unwrap();
    }
    let file = {
        let index = VaultIndex::open(&root).unwrap();
        index.catch_up().unwrap();
        index.read(|index| index.file().to_path_buf())
    };
    let mut bytes = fs::read(&file).unwrap();
    bytes[8192..].fill(0xa5);
    fs::write(&file, bytes).unwrap();
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.to_path_buf();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.notes.len()), 300);
    let path = root.join("n7.md");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
    watch(cx);
    shell.update(cx, |s, cx| s.load_backlinks(cx));
    cx.run_until_parked();
    let from = shell.read_with(cx, |s, _| s.backlinks.rows.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>());
    assert_eq!(from, [root.join("n6.md")]);
}

/// What the library or another copy of the app writes, each telling the index itself, still reaches the lists.
#[gpui::test]
fn what_others_tell_the_index_reaches_the_lists(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "others-index");
    let ours = index(&shell, cx);
    IndexedVault::new(ours).create(&place("Bibliothèque.md"), b"# B\n").unwrap();
    watch(cx);
    assert_eq!(names(&shell, cx), ["Bibliothèque"]);
    let other = Arc::new(VaultIndex::open(&root).unwrap());
    IndexedVault::new(other).create(&place("Copie.md"), b"# C\n").unwrap();
    watch(cx);
    assert_eq!(names(&shell, cx), ["Bibliothèque", "Copie"]);
    // Nothing more: the lists are not made again at each look.
    let state = shell.read_with(cx, |s, _| s.indexing.state);
    watch(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.indexing.state), state);
}

/// The pause between two looks grows with what a look takes. That is told by the clock the pause is counted on: by
/// another one, a computer that is busy would have the tests wait for minutes that never pass.
#[gpui::test]
fn a_look_is_timed_by_the_clock_that_waits(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "look-timed");
    fs::write(root.join("Un.md"), "# Un\n").unwrap();
    watch(cx);
    assert_eq!(names(&shell, cx), ["Un"], "the vault was looked at");
    assert_eq!(shell.read_with(cx, |s, _| s.indexing.took), Duration::ZERO);
}

/// Two renames at once would each miss the links the other moves.
#[test]
fn a_rename_waits_for_that_of_another_copy() {
    let root = TempDir::new("rename-alone");
    let _config = isolated_config(&root);
    fs::write(root.join("a.md"), "").unwrap();
    let (ours, other) = (VaultIndex::open(&root).unwrap(), VaultIndex::open(&root).unwrap());
    ours.catch_up().unwrap();
    let file = other.read(|index| index.file().to_path_buf());
    let renaming = store::relink::renaming_alone(&file).unwrap();
    let change = renames::Change { path: root.join("a.md"), to: Some(root.join("b.md")), ..renames::Change::default() };
    std::thread::scope(|threads| {
        let work = threads.spawn(|| renames::carry_out(&ours, &change, &Default::default()).unwrap());
        std::thread::sleep(Duration::from_millis(200));
        assert!(root.join("a.md").exists());
        drop(renaming);
        work.join().unwrap();
    });
    assert!(root.join("b.md").exists() && !root.join("a.md").exists());
}

#[gpui::test]
fn the_library_opens_with_the_vault_and_follows_its_settings(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-opens");
    let shelf = shell.read_with(cx, |s, _| s.library.shelf.clone()).expect("the library is open");
    assert!(Arc::ptr_eq(shelf.index(), &index(&shell, cx)), "one index for both");
    assert!(!root.join(".stacks").exists(), "nothing is written for that");
    let folder = |cx: &mut Cx| {
        shell.read_with(cx, |s, _| s.library.shelf.as_ref().unwrap().library.settings().references_folder.clone())
    };
    let write = |text: &str| {
        fs::create_dir_all(root.join(".stacks")).unwrap();
        fs::write(root.join(SETTINGS_PATH), text).unwrap();
    };
    write(r#"{"referencesFolder": "Sources"}"#);
    watch(cx);
    assert_eq!(folder(cx), "Sources");
    // The same settings, looked at again and again: nothing is drawn for them.
    let drawn = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = drawn.clone();
    let _watching = cx.update(|_, cx| cx.observe(&shell, move |_, _| count.set(count.get() + 1)));
    cx.executor().advance_clock(WATCH * 3);
    cx.run_until_parked();
    assert_eq!(drawn.get(), 0);
    // Half written by a sync: said once, and those in use stay.
    write("{\"referencesFolder\"");
    watch(cx);
    watch(cx);
    let said = |s: &Shell| s.toasts.iter().filter(|t| t.text.contains("réglages de la bibliothèque")).count();
    assert_eq!((folder(cx), shell.read_with(cx, |s, _| said(s))), ("Sources".into(), 1));
    write(r#"{"referencesFolder": "Lectures"}"#);
    watch(cx);
    assert_eq!(folder(cx), "Lectures");
}

/// Settings that cannot be read when the vault opens: the notes are there, the library waits for them.
#[gpui::test]
fn a_library_whose_settings_are_broken_opens_once_mended(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-broken");
    let other = root.join("Autre");
    fs::create_dir_all(other.join(".stacks")).unwrap();
    fs::write(other.join("Note.md"), "# Note\n").unwrap();
    fs::write(other.join(SETTINGS_PATH), "{").unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(other.clone(), window, cx));
    cx.run_until_parked();
    assert_eq!(names(&shell, cx), ["Note"]);
    assert!(shell.read_with(cx, |s, _| s.library.shelf.is_none() && s.told(Tone::Failed, "library.json")));
    fs::write(other.join(SETTINGS_PATH), "{}").unwrap();
    watch(cx);
    let shelf = shell.read_with(cx, |s, _| s.library.shelf.clone()).expect("open once mended");
    assert_eq!(shelf.index().vault().root(), other);
}
