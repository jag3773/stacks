//! The walk over a vault ends, whatever is in it, finds exactly what it should, and changes nothing.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::{fs, sync::mpsc, time::Duration};

use common::{bytes, path, small, write};
use platform::scratch::TempDir;
use store::{
    Profile, ScanPolicy, Vault,
    walk::{WalkReport, walk},
};

/// The paths found, folders with a `/`, and the report. On a thread: a walk that hangs fails the test.
fn found(root: &TempDir, policy: ScanPolicy) -> (Vec<String>, WalkReport) {
    let (done, wait) = mpsc::channel();
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let report = walk(&root, &policy, &mut |batch| {
            assert!(batch.len() <= 500);
            all.extend(batch.iter().map(|e| format!("{}{}", e.path, if e.folder { "/" } else { "" })));
        });
        all.sort();
        done.send((all, report)).unwrap();
    });
    wait.recv_timeout(Duration::from_secs(30)).expect("the walk ends")
}

#[cfg(unix)]
#[test]
fn a_home_folder_is_walked_without_what_programs_made() {
    use std::os::unix::fs::symlink;
    let (root, outside) = (TempDir::new("home"), TempDir::new("home-out"));
    write(&outside, "secret.md", "x");
    for file in ["notes/a.md", "notes/b.pdf", "app/README.md", "app/main.rs", "app/node_modules/x/README.md"] {
        write(&root, file, "x");
    }
    write(&root, "Library/cache.md", "x");
    write(&root, ".ssh/key.md", "x");
    write(&root, "notes/latin.md", b"\xe9");
    let huge = fs::File::create(root.join("notes/huge.md")).unwrap();
    huge.set_len(50_000_000).unwrap();
    symlink(&*root, root.join("notes/up")).unwrap();
    symlink(&*outside, root.join("out")).unwrap();
    symlink(outside.join("secret.md"), root.join("notes/out.md")).unwrap();
    symlink("nowhere", root.join("notes/broken.md")).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(root.join("notes/x.md")).status().unwrap().success());
    let before = bytes(&root.join("app"));
    let kept = ["app/", "app/README.md", "notes/", "notes/a.md", "notes/b.pdf", "notes/huge.md", "notes/latin.md"];
    let (all, report) = found(&root, ScanPolicy::new(Profile::Folders));
    assert_eq!(all, kept);
    assert!(report.unreadable.is_empty() && report.links.len() == 2, "{report:?}");
    assert_eq!(bytes(&root.join("app")), before);
    // The index of it ends too, and says the large note is one.
    let vault = Vault::with_policy(&root, ScanPolicy::new(Profile::Folders)).unwrap();
    let index = store::Index::open(&vault, &TempDir::new("home-cache")).unwrap();
    assert_eq!(index.note(&path("notes/huge.md")).unwrap().state, store::index::State::TooLarge);
    assert_eq!(index.notes().len(), 4);
}

#[cfg(unix)]
#[test]
fn loops_end_and_a_note_is_found_once() {
    use std::os::unix::fs::symlink;
    let root = TempDir::new("loops");
    write(&root, "z/real/note.md", "x");
    // `a` comes before `z`: the real folder still wins.
    symlink(root.join("z/real"), root.join("a")).unwrap();
    symlink(&*root, root.join("z/real/loop")).unwrap();
    symlink("self", root.join("self")).unwrap();
    symlink(root.join("z/real/note.md"), root.join("linked.md")).unwrap();
    let (all, _) = found(&root, ScanPolicy::new(Profile::Notes));
    assert_eq!(all, ["linked.md", "z/", "z/real/", "z/real/note.md"]);
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_is_said_and_the_rest_is_found() {
    use std::os::unix::fs::PermissionsExt;
    let root = TempDir::new("closed");
    write(&root, "closed/in.md", "x");
    write(&root, "open/in.md", "x");
    let mode = |m| fs::set_permissions(root.join("closed"), fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    let (all, report) = found(&root, ScanPolicy::new(Profile::Notes));
    let enforced = fs::read_dir(root.join("closed")).is_err();
    mode(0o755);
    if !enforced {
        return eprintln!("permissions are not enforced here (root?): skipped");
    }
    assert_eq!(all, ["closed/", "open/", "open/in.md"]);
    assert_eq!(report.unreadable, [(path("closed"), std::io::ErrorKind::PermissionDenied)]);
}

/// Names a disk may hold and a vault cannot, and two names that are one path.
#[cfg(target_os = "linux")]
#[test]
fn odd_names_are_reported() {
    use std::os::unix::ffi::OsStrExt;
    let root = TempDir::new("odd-names");
    write(&root, "Cafe\u{301}.md", "decomposed");
    write(&root, "Caf\u{e9}.md", "composed");
    write(&root, "a\\b.md", "x");
    write(&root, "line\nbreak.md", "x");
    fs::write(root.join(std::ffi::OsStr::from_bytes(b"caf\xe9.md")), "x").unwrap();
    let (all, report) = found(&root, ScanPolicy::new(Profile::Notes));
    assert_eq!(all, ["Caf\u{e9}.md"]);
    assert_eq!(report.twins, [root.join("Cafe\u{301}.md")]);
    assert_eq!(report.unnamed.len(), 3);
    // The one listed is the one opened.
    let vault = Vault::open(&root).unwrap();
    assert_eq!(vault.read_text(&path("Caf\u{e9}.md")).unwrap(), "composed");
    fs::remove_file(root.join("Caf\u{e9}.md")).unwrap();
    assert_eq!(vault.read_text(&path("Caf\u{e9}.md")).unwrap(), "decomposed");
}

#[test]
fn folders_come_before_what_they_hold() {
    let s = small("order", &[("b/c/d.md", ""), ("a/x.md", ""), ("b.md", "")]);
    let mut order = Vec::new();
    walk(&s.root, s.vault.policy(), &mut |batch| order.extend(batch.iter().map(|e| e.path.to_string())));
    let at = |p: &str| order.iter().position(|o| o == p).unwrap();
    assert!(at("b") < at("b/c") && at("b/c") < at("b/c/d.md") && at("a") < at("a/x.md"), "{order:?}");
}
