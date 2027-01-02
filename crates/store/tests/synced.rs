#![allow(clippy::disallowed_methods, reason = "the tests play the other programs that write in a vault")]

mod common;

use std::{
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::channel,
    },
    time::{Duration, Instant},
};

use common::{path, paths, receive, sum, synced, text, write};
use logic::sync::filter::Rules;
use platform::scratch::TempDir;
use store::{StoreError, Vault, VaultPath, synced::Found, watch};

fn rules(lines: &[&str]) -> Rules {
    Rules::parse(lines).unwrap()
}

fn names(found: &Found) -> Vec<&str> {
    let mut names: Vec<_> = found.files.iter().map(|(path, _)| path.as_str()).collect();
    names.sort();
    names
}

#[test]
fn obsidian_settings_are_written_only_by_a_vault_open_for_sync() {
    let (root, sync) = synced("sync-obsidian", &[(".obsidian/app.json", "{}"), ("a.md", "{}")]);
    let app = Vault::open(&root).unwrap();
    let (own, other) = (path(".obsidian/app.json"), path(".Obsidian/new.json"));
    let refused = |done: Result<(), StoreError>| assert!(matches!(done, Err(StoreError::Outside(_))), "{done:?}");
    refused(app.stage(&own).map(drop));
    let other_refused = |done: Result<(), StoreError>| {
        assert!(matches!(done, Err(StoreError::Outside(_) | StoreError::NameTaken(_))), "{done:?}");
    };
    other_refused(app.stage(&other).map(drop));
    refused(app.write(&own, b"x"));
    refused(app.trash_holding(&own, &sum("{}")));
    refused(app.rename_holding(&own, &path("b.json"), &sum("{}")).map(drop));
    other_refused(app.rename_holding(&path("a.md"), &other, &sum("{}")).map(drop));
    assert_eq!(text(&root.join(".obsidian/app.json")), "{}");
    receive(&sync, ".obsidian/app.json", "{ }", Some("{}"), 0).unwrap();
    assert_eq!(text(&root.join(".obsidian/app.json")), "{ }");
    refused(sync.stage(&VaultPath::root()).map(drop));
}

#[test]
fn hidden_files_are_seen_and_what_the_rules_leave_out_is_not_entered() {
    let (_root, vault) = synced(
        "sync-scan",
        &[
            ("a.md", "a"),
            (".hidden/b.bin", "b"),
            (".obsidian/app.json", "{}"),
            (".git/HEAD", "x"),
            (".git/Cafe\u{301}", "x"),
            (".git/Caf\u{e9}", "x"),
            ("sub/.git", "gitdir: x"),
            ("sub/big.pdf", "0123456789"),
        ],
    );
    let usual = rules(&[".git", ".obsidian/", "larger:9B"]);
    let found = vault.find_files(&usual);
    assert_eq!(names(&found), [".hidden/b.bin", "a.md"]);
    assert!(found.skipped.is_empty() && found.blind.is_empty(), "{found:?}");
    let all = vault.find_files(&rules(&[]));
    assert_eq!(all.files.len(), 7);
    assert_eq!(vault.look(&path("sub/big.pdf")).unwrap().unwrap().size, 10);
    let at = |list: &[&str]| {
        let list: Vec<_> = list.iter().map(|p| path(p)).collect();
        vault.find_files_at(&list, &usual)
    };
    assert_eq!(names(&at(&["a.md", "gone.md", "gone/x", "a.md/x", ".git/HEAD", ".git", "sub/.git"])), ["a.md"]);
    assert_eq!(names(&at(&[".hidden", ".hidden/b.bin", ".hidden-not", "a.md", "a.md"])), [".hidden/b.bin", "a.md"]);
    assert_eq!(names(&at(&["", "a.md"])), [".hidden/b.bin", "a.md"]);
}

#[cfg(target_os = "linux")]
#[test]
fn what_cannot_be_synced_is_said_and_not_followed() {
    use std::os::unix::{ffi::OsStrExt, fs::symlink};
    let (root, vault) = synced(
        "sync-odd",
        &[
            ("real/a.md", "a"),
            ("Cafe\u{301}.md", "x"),
            ("Caf\u{e9}.md", "x"),
            ("E\u{301}/in.md", "x"),
            ("\u{c9}/other.md", "x"),
        ],
    );
    let out = TempDir::new("sync-odd-out");
    write(&out, "secret.md", "x");
    symlink(&*out, root.join("out")).unwrap();
    symlink(root.join("real/a.md"), root.join("link.md")).unwrap();
    symlink("nowhere", root.join("broken.md")).unwrap();
    symlink("nowhere", root.join("broken.tmp")).unwrap();
    fs::write(root.join("a\\b.md"), "x").unwrap();
    fs::write(root.join(std::ffi::OsStr::from_bytes(b"real/caf\xe9.md")), "x").unwrap();
    assert!(std::process::Command::new("mkfifo").arg(root.join("pipe.md")).status().unwrap().success());
    let found = vault.find_files(&rules(&["*.tmp"]));
    assert_eq!(names(&found), ["Caf\u{e9}.md", "real/a.md", "\u{c9}/other.md"]);
    assert_eq!(found.skipped.len(), 8, "{:#?}", found.skipped);
    assert!(found.skipped.contains(&"out: a symbolic link, which sync does not follow".to_string()));
    assert_eq!(paths(&found.blind), ["\u{c9}"]);
    for odd in ["link.md", "broken.md", "pipe.md", "out", "out/secret.md", "out/none.md"] {
        assert!(vault.look(&path(odd)).unwrap().is_some(), "{odd}");
        assert!(matches!(vault.open_file(&path(odd)), Err(StoreError::NotAFile(_))), "{odd}");
        assert!(vault.trash_holding(&path(odd), &sum("x")).is_err(), "{odd}");
        assert!(receive(&vault, odd, "y", None, 0).is_err(), "{odd}");
        assert!(receive(&vault, odd, "y", Some("x"), 0).is_err(), "{odd}");
    }
    assert!(matches!(vault.stage(&path("out/new.md")), Err(StoreError::NameTaken(_))));
    assert!(matches!(vault.stage(&path("real/a.md/x.md")), Err(StoreError::NameTaken(_))));
    assert_eq!(common::bytes(&out), [(out.join("secret.md"), b"x".to_vec())]);
    let odd = vault.find_files_at(&[path("out/secret.md"), path("link.md")], &rules(&[]));
    assert!(odd.files.is_empty() && odd.skipped.len() == 2, "{odd:?}");
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_is_blind() {
    use std::os::unix::fs::PermissionsExt;
    let (root, vault) = synced("sync-closed", &[("closed/a.md", "a"), ("names/b.md", "b"), ("c.md", "c")]);
    let mode = |dir: &str, m| fs::set_permissions(root.join(dir), fs::Permissions::from_mode(m)).unwrap();
    mode("closed", 0o000);
    mode("names", 0o444);
    let enforced = fs::read_dir(root.join("closed")).is_err();
    let found = vault.find_files(&rules(&[]));
    let asked = vault.find_files_at(&[path("closed/a.md"), path("names")], &rules(&[]));
    let look = vault.look(&path("closed/a.md"));
    mode("closed", 0o755);
    mode("names", 0o755);
    if !enforced {
        return eprintln!("permissions are not enforced here (root?): skipped");
    }
    assert_eq!(names(&found), ["c.md"]);
    let sorted = |found: &Found| {
        let mut blind: Vec<String> = found.blind.iter().map(ToString::to_string).collect();
        blind.sort();
        blind
    };
    assert_eq!(found.unread.len(), 2, "both are told");
    assert_eq!(sorted(&found), ["closed", "names"]);
    assert_eq!(sorted(&asked), ["closed/a.md", "names"]);
    assert!(look.is_err());
}

#[test]
fn a_file_saved_while_its_folder_is_read_is_not_taken_for_gone() {
    let (root, vault) = synced("sync-churn", &[("a.md", "a")]);
    (0..300).for_each(|n| write(&root, &format!("{n}.md"), "x"));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) {
                fs::write(root.join("new"), "b").unwrap();
                fs::rename(root.join("new"), root.join("a.md")).unwrap();
            }
        });
        for _ in 0..50 {
            let found = vault.find_files(&rules(&[]));
            assert!(names(&found).contains(&"a.md") || paths(&found.blind) == [""]);
        }
        stop.store(true, Ordering::Relaxed);
    });
    assert!(vault.find_files(&rules(&[])).blind.is_empty());
}

#[test]
fn a_file_moves_if_it_is_the_one_expected() {
    let (root, vault) = synced("sync-rename", &[("a/b/x.md", "x"), ("a/y.md", "y"), ("z.md", "z")]);
    let go = |from: &str, to: &str, text: &str| vault.rename_holding(&path(from), &path(to), &sum(text));
    assert!(matches!(go("z.md", "a/y.md", "z"), Err(StoreError::NameTaken(_))));
    assert!(matches!(go("z.md", "a/Y.md", "z"), Err(StoreError::NameTaken(_))));
    assert!(matches!(go("z.md", "new/z.md", "other"), Err(StoreError::ChangedOnDisk(_))));
    assert!(matches!(go("none.md", "new/z.md", "z"), Err(StoreError::NotFound(_))));
    assert!(!root.join("new").exists());
    let stamp = go("z.md", "Z.md", "z").unwrap();
    assert!(store::fs::listed(&root.join("Z.md")) && !store::fs::listed(&root.join("z.md")));
    assert_eq!(vault.look(&path("Z.md")).unwrap(), Some(stamp));
    assert_eq!(vault.look(&path("z.md")).unwrap(), None);
    go("a/b/x.md", "A/b/x.md", "x").unwrap();
    assert!(store::fs::listed(&root.join("A")) && root.join("A/b/x.md").exists());
    go("a/b/x.md", "A/b/x.md", "x").unwrap();
    go("A/b/x.md", "c/x.md", "x").unwrap();
    assert!(!root.join("A/b").exists(), "a folder left empty is removed");
    assert_eq!(fs::read_dir(root.join("c")).unwrap().count(), 1);
    assert_eq!(names(&vault.find_files(&rules(&[]))).len(), 3);
}

#[test]
fn a_file_deleted_elsewhere_goes_to_the_trash_with_the_folders_it_leaves_empty() {
    let (root, vault) = synced(
        "sync-trash",
        &[("a/b/c/x.md", "x"), ("a/y.md", "y"), ("d/left/out.tmp", "o"), ("d/left/z.md", "z"), ("top.md", "t")],
    );
    fs::create_dir_all(root.join("a/empty")).unwrap();
    let go = |at: &str, text: &str| vault.trash_holding(&path(at), &sum(text));
    assert!(matches!(go("a/b/c/x.md", "other"), Err(StoreError::ChangedOnDisk(_))));
    go("a/b/c/x.md", "x").unwrap();
    assert!(!root.join("a/b").exists() && root.join("a/empty").exists());
    go("d/left/z.md", "z").unwrap();
    assert!(root.join("d/left/out.tmp").exists());
    go("top.md", "t").unwrap();
    assert!(root.exists());
    assert_eq!(text(&root.join(".trash/x.md")), "x");
    assert!(matches!(go("top.md", "t"), Err(StoreError::NotFound(_))));
    assert!(matches!(go(".trash/x.md", "x"), Err(StoreError::Io(..))));
    assert_eq!(text(&root.join(".trash/x.md")), "x");
}

#[test]
fn a_file_being_received_is_not_seen_whatever_the_rules() {
    let (_root, vault) = synced("sync-staging", &[("sub/a.md", "a")]);
    let file = vault.stage(&path("sub/b.md")).unwrap();
    let staged = |found: &Found| found.files.iter().any(|(path, _)| path.name().starts_with(".stacks-"));
    let on_disk = fs::read_dir(vault.absolute(&path("sub"))).unwrap().flatten().map(|entry| entry.file_name());
    let name = on_disk.map(|name| name.into_string().unwrap()).find(|name| name.starts_with(".stacks-")).unwrap();
    assert!(!staged(&vault.find_files(&rules(&[]))));
    assert!(!staged(&vault.find_files_at(&[path(&format!("sub/{name}"))], &rules(&[]))));
    drop(file);
}

#[test]
fn hidden_folders_are_watched_as_the_rules_say() {
    let (root, _) = synced("sync-watch", &[(".hidden/a", "a"), (".git/HEAD", "x"), ("b.md", "b")]);
    let out = TempDir::new("sync-watch-out");
    let vault = Vault::for_sync(&root, rules(&[".git", "*.tmp"])).unwrap();
    let (tell, seen) = channel();
    let watching =
        watch::watch(&vault, &[], move |what| tell.send(what).unwrap()).expect("the system watches a folder");
    assert_eq!(watching.missed(), 0);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&*out, root.join("out")).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    write(&out, "secret.md", "x");
    write(&root, ".git/HEAD", "y");
    write(&root, "x.tmp", "y");
    write(&root, ".obsidian/made/now.json", "{}");
    write(&root, ".hidden/a", "b");
    let (start, mut all) = (Instant::now(), Vec::new());
    while !(all.contains(&path(".hidden/a")) && all.iter().any(|p: &VaultPath| p.as_str().starts_with(".obsidian"))) {
        assert!(start.elapsed() < Duration::from_secs(20), "{all:?}");
        match seen.recv_timeout(Duration::from_millis(200)) {
            Ok(watch::Seen::Paths(more)) => all.extend(more),
            Ok(watch::Seen::Lost) => panic!("events were lost"),
            Err(_) => {}
        }
    }
    let not = |p: &VaultPath| p.is_in(&path(".git")) || p.as_str().ends_with(".tmp") || p.as_str().starts_with("out/");
    assert!(!all.iter().any(not), "{all:?}");
}
