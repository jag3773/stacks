//! Vaults as people have them: folders that are links, names two systems spell in two ways, a home folder, a
//! folder that refuses to be written, a disk that is full.

use library::{
    automatic::Mode,
    identifiers::detect_identifier,
    library::Added,
    maintenance::{check, duplicate_groups},
    merge::plan_merge,
    traits::{LibraryError, VaultAccess},
};

use super::{
    journeys::{Ui, crossref, paper},
    *,
};

const FILED: &str = "quistQuietHarbours2020.pdf";

/// The attachments and the inbox are links to folders: one elsewhere in the vault, one out of it.
#[cfg(unix)]
#[test]
fn folders_that_are_links_hold_the_library_too() {
    if !made::pdfium() {
        return;
    }
    let (d, away) = (
        disk(&[(
            "Files/readme.md",
            "---\ncitekey: readme\ntype: book\ntitle: T\nauthors: [A]\nyear: 2000\npublisher: P\n---\n",
        )]),
        TempDir::new("away"),
    );
    fs::create_dir(d.root.join("References")).unwrap();
    std::os::unix::fs::symlink("../Files", d.root.join("References/attachments")).unwrap();
    std::os::unix::fs::symlink(&*away, d.root.join("Inbox")).unwrap();
    fs::write(away.join("a.pdf"), paper(false)).unwrap();
    d.index.catch_up().unwrap();
    let shelf = d.shelf(&crossref());
    let mut said = Vec::new();
    let tally = block_on(shelf.inbox.process_all(Mode::Asked, |_, done| said.push(format!("{done:?}")))).unwrap();
    assert_eq!((tally.done, tally.total), (1, 1), "{said:?}");
    let note = path("References/quistQuietHarbours2020.md");
    assert_eq!(fs::read(d.root.join("Files").join(FILED)).unwrap(), paper(false));
    assert_eq!(fs::read_dir(&*away).unwrap().count(), 0);
    let pdf = shelf.library.pdf_of(&note).expect("the note has its file");
    assert_eq!(d.vault().read_bytes(&pdf).unwrap(), paper(false));
    let report = check(&shelf.library).unwrap();
    assert!(report.repairs.is_empty() && library::health::problem_count(&report) == 0, "{report:?}");
    // It is known when it comes again.
    fs::write(away.join("again.pdf"), paper(false)).unwrap();
    let mut said = Vec::new();
    block_on(shelf.inbox.process_all(Mode::Asked, |_, done| said.push(format!("{done:?}")))).unwrap();
    assert!(said.len() == 1 && said[0].contains("AlreadyFiled"), "{said:?}");
    assert_eq!(fs::read_dir(d.root.join("Files")).unwrap().count(), 2);
}

/// Two notes whose names differ by case only, as a vault synced from Linux may have.
#[test]
fn notes_that_differ_by_case_only_are_never_taken_for_one_another() {
    let one = "---\ncitekey: smith\ndoi: 10.1000/x\n---\nOne.\n";
    let d = disk(&[("References/smith.md", one), ("Drafts/a.md", "[[smith]]\n")]);
    if d.root.join("References/SMITH.md").exists() {
        return eprintln!("this disk ignores case: skipped");
    }
    put(&d.root, "References/Smith.md", one.replace("One", "Two"));
    d.index.catch_up().unwrap();
    let shelf = d.shelf(&server::empty());
    let before = d.files();
    for group in duplicate_groups(&shelf.library).unwrap() {
        assert!(matches!(plan_merge(&shelf.library, &group.paths[0], &group.paths[1]), Err(LibraryError::Invalid(_))));
    }
    let turn = block_on(shelf.library.exclusive()).unwrap();
    turn.regenerate_citekey(&path("References/smith.md")).ok();
    turn.regenerate_citekey(&path("References/Smith.md")).ok();
    let after = d.visible();
    let text = |bytes: &Vec<u8>| String::from_utf8_lossy(bytes).into_owned();
    let all: String = after.values().map(text).collect();
    assert!(all.contains("One.") && all.contains("Two.") && after.len() == before.len(), "{after:?}");
}

/// The tablet's sync spells the accents as a Mac does: the PDF is there, and is not sent beside itself.
#[test]
fn a_pdf_the_tablet_spells_in_another_way_is_the_same() {
    if !made::pdfium() {
        return;
    }
    let (composed, split) = ("Caf\u{e9}.pdf", "Cafe\u{301}.pdf");
    let (d, tablet) =
        (disk(&[("References/a.md", "---\nattachments: [\"[[Caf\u{e9}.pdf]]\"]\n---\n")]), TempDir::new("nfd"));
    put(&d.root, &format!("References/attachments/{composed}"), paper(false));
    fs::write(tablet.join(split), paper(false)).unwrap();
    d.index.catch_up().unwrap();
    let shelf = d.shelf(&server::empty());
    let set = async {
        shelf.library.exclusive().await?.change_settings(|s| s.tablet_folder = tablet.to_str().unwrap().into())
    };
    block_on(set).unwrap();
    let ui = Ui::default();
    let trip = shelf.round_trip(&ui);
    block_on(trip.send(&path("References/a.md"))).unwrap();
    assert_eq!(fs::read_dir(&*tablet).unwrap().count(), 1, "one file, under the name it had");
    fs::write(tablet.join(split), paper(true)).unwrap();
    assert_eq!(block_on(trip.check_all(true)), Ok(1));
    assert_eq!(d.vault().read_bytes(&path(&format!("References/attachments/{composed}"))).unwrap(), paper(true));
}

/// A note a Mac named, with its accents apart: found, renamed and merged as any other.
#[test]
fn a_note_named_by_a_mac_is_merged_with_the_links_to_it() {
    let text = |citekey: &str, body: &str| format!("---\ncitekey: {citekey}\ndoi: 10.1000/x\n---\n{body}\n");
    let (kept, split) = (text("kept", "Kept."), text("cafe", "Only here."));
    let d = disk(&[
        ("References/kept.md", kept.as_str()),
        ("References/Cafe\u{301}.md", split.as_str()),
        ("a.md", "[[Caf\u{e9}]] [[cafe\u{301}|x]] [y](References/Caf%C3%A9.md)\n"),
    ]);
    d.vault().rename_and_relink(&path("References/Caf\u{e9}.md"), &path("References/Th\u{e9}.md")).unwrap();
    assert_eq!(d.text("a.md"), "[[Th\u{e9}]] [[Th\u{e9}|x]] [y](References/Th%C3%A9.md)\n");
    fs::rename(d.root.join("References/Th\u{e9}.md"), d.root.join("References/The\u{301}.md")).unwrap();
    let shelf = d.shelf(&server::empty());
    let plan = plan_merge(&shelf.library, &path("References/kept.md"), &path("References/Th\u{e9}.md")).unwrap();
    let done = block_on(async { library::merge::merge(&shelf.library.exclusive().await.unwrap(), &[plan]) });
    assert_eq!((done.merged, done.stopped), (1, None));
    assert_eq!(d.text("a.md"), "[[kept]] [[kept|x]] [y](kept.md)\n");
    assert!(d.text("References/kept.md").contains("Only here."));
    let mut files = d.files();
    // Where the note was, for its way back.
    files.retain(|name, _| name != ".trash/.origins");
    assert!(
        files.len() == 3 && files.iter().any(|(name, text)| name.starts_with(".trash/") && *text == split.as_bytes())
    );
}

/// Runs a test of this file again in a process of its own, with another home folder or fewer rights.
fn again(test: &str, key: &str, root: &Path, command: &mut std::process::Command) {
    let done = command.args(["--exact", test, "--nocapture"]).env(key, root).output().unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success() && said.contains("1 passed"), "{said}");
}

const HOME: &str = "STACKS_HOST_HOME";

/// The vault is the home folder, where programs keep countless files that are not notes.
#[test]
fn a_home_folder_is_a_vault_whose_other_files_are_left_alone() {
    let Some(root) = std::env::var_os(HOME) else {
        let root = TempDir::new("home");
        for n in 0..2000 {
            put(&root, &format!("code/app/src/{}/f{n}.rs", n % 50), "x");
            put(&root, &format!("code/app/node_modules/{}/README.md", n), "---\ndoi: 10.5555/quiet\n---\n");
            put(&root, &format!(".cache/{}/n{n}.md", n % 50), "[[book]]");
        }
        let book = Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures/formats/harbour-lights.azw3");
        put(&root, "Inbox/book.azw3", fs::read(book).unwrap());
        put(&root, "Inbox/paper.pdf", paper(false));
        let exe = std::env::current_exe().unwrap();
        let mut command = std::process::Command::new(exe);
        let test = "names::a_home_folder_is_a_vault_whose_other_files_are_left_alone";
        return again(
            test,
            HOME,
            &root,
            command.env("HOME", &*root).env("USERPROFILE", &*root).env("STACKS_TEST_ENV_FOLDERS", "1"),
        );
    };
    if !made::pdfium() {
        return;
    }
    let (root, cache) = (Path::new(&root), TempDir::new("home-cache"));
    let index = Arc::new(VaultIndex::open_in(root, &cache).unwrap());
    index.catch_up().unwrap();
    assert_eq!(index.vault().policy().profile, store::policy::Profile::Folders);
    let shelf = Shelf::with_network(index.clone(), crossref().network()).unwrap();
    assert!(shelf.library.vault().list(&VaultPath::root()).unwrap().len() < 10);
    let mut said = Vec::new();
    let tally = block_on(shelf.inbox.process_all(Mode::Asked, |_, done| said.push(format!("{done:?}")))).unwrap();
    assert_eq!((tally.done, tally.total), (2, 2), "the book too: {said:?}");
    for note in shelf.library.reference_files().unwrap() {
        assert!(shelf.library.main_attachment(&note).is_some(), "{note} has its file");
    }
    assert_eq!(library::health::problem_count(&check(&shelf.library).unwrap()), 0);
}

const DENIED: &str = "STACKS_HOST_DENIED";

/// Every folder refuses to be written, one at a time: what cannot be done is said, and nothing is lost.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_loses_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let Some(base) = std::env::var_os(DENIED) else {
        let base = TempDir::new("denied");
        fs::set_permissions(&*base, fs::Permissions::from_mode(0o777)).unwrap();
        // Root writes everywhere: the test then runs as another user.
        put(&base, "probe/x", "");
        fs::set_permissions(base.join("probe"), fs::Permissions::from_mode(0o555)).unwrap();
        let root = fs::write(base.join("probe/y"), "").is_ok();
        let exe = base.join("test");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        // Away from the target folder, the copy finds PDFium beside itself.
        if let Some(library) = made::downloaded() {
            fs::copy(&library, base.join(library.file_name().unwrap())).unwrap();
        }
        let mut command = std::process::Command::new(if root { "setpriv".as_ref() } else { exe.as_os_str() });
        if root {
            command.args(["--reuid", "65534", "--regid", "65534", "--clear-groups"]).arg(&exe);
        }
        if root && std::process::Command::new("setpriv").arg("--version").output().is_err() {
            return eprintln!("no other user to be: skipped");
        }
        let test = "names::a_folder_that_cannot_be_written_loses_nothing";
        return again(test, DENIED, &base, command.env("TMPDIR", &*base));
    };
    if !made::pdfium() {
        return;
    }
    let base = Path::new(&base);
    for (n, denied) in ["", "References", "References/attachments", "Inbox", ".trash", ".stacks"].iter().enumerate() {
        let root = base.join(format!("v{n}"));
        for folder in ["References/attachments", "Inbox", ".trash", ".stacks"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        put(&root, "Inbox/a.pdf", paper(false));
        put(&root, "References/k.md", "---\ncitekey: k\ndoi: 10.1000/k\n---\nMine.\n");
        put(&root, "References/l.md", "---\ncitekey: l\ndoi: 10.1000/k\n---\nOther.\n");
        let allow = |mode| fs::set_permissions(root.join(denied), fs::Permissions::from_mode(mode)).unwrap();
        allow(0o555);
        let index = Arc::new(VaultIndex::open_in(&root, &base.join(format!("c{n}"))).unwrap());
        index.catch_up().unwrap();
        let shelf = Shelf::with_network(index, crossref().network()).unwrap();
        let filed = block_on(shelf.inbox.process(&path("Inbox/a.pdf"), Mode::Asked));
        let plan = plan_merge(&shelf.library, &path("References/k.md"), &path("References/l.md")).unwrap();
        let merged = block_on(async { library::merge::merge(&shelf.library.exclusive().await.unwrap(), &[plan]) });
        let data = block_on(shelf.look_up(&detect_identifier("10.5555/quiet").unwrap())).data.unwrap();
        let added: Result<Added, _> = block_on(async { shelf.library.exclusive().await?.add(&data, "queued") });
        allow(0o755);
        let files = all_files(&root);
        let count = |what: &[u8]| files.values().filter(|b| b.windows(what.len()).any(|w| w == what)).count();
        assert_eq!(files.values().filter(|bytes| **bytes == paper(false)).count(), 1, "{denied}: {:?}", files.keys());
        assert!(count(b"Mine.") == 1 && count(b"Other.") >= 1, "{denied}: {:?}", files.keys());
        assert!(!files.keys().any(|name| name.ends_with(".tmp")), "{denied}: {:?}", files.keys());
        println!("{denied:?}: {filed:?}\n   {merged:?}\n   {added:?}");
        assert!(filed.is_ok() || filed.is_err_and(|e| matches!(e, LibraryError::Io(_))), "{denied}");
    }
}
