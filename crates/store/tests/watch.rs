//! The watcher tells of changes by their paths, and what `apply` makes of them is what is on the disk.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::{
    fs,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use common::{path, small, write};
use store::{
    Index,
    watch::{Seen, watch},
};

/// Takes in what is seen until `ready`, or fails after 20 s.
fn until(seen: &Receiver<Seen>, index: &mut Index, ready: impl Fn(&Index) -> bool) {
    let start = Instant::now();
    while !ready(index) {
        assert!(start.elapsed() < Duration::from_secs(20), "not seen: {}", index.dump());
        match seen.recv_timeout(Duration::from_millis(200)) {
            Ok(Seen::Paths(paths)) => {
                assert!(paths.iter().all(|p| !p.is_hidden()), "{paths:?}");
                index.apply(&paths).unwrap();
            }
            Ok(Seen::Lost) => drop(index.refresh().unwrap()),
            Err(_) => {}
        }
    }
}

#[test]
fn changes_come_as_paths() {
    let s = small("watch", &[("a.md", "a"), ("dir/b.md", "b"), (".obsidian/x.json", "{}")]);
    let mut index = s.index();
    let (tell, seen) = channel();
    let watching = watch(&s.vault, &[], move |what| tell.send(what).unwrap()).expect("the system watches a folder");
    assert_eq!(watching.missed(), 0);
    let has = |name: &'static str| move |index: &Index| index.note(&path(name)).is_some();
    write(&s.root, ".obsidian/x.json", "{ }");
    write(&s.root, "dir/new.md", "[[a]]");
    until(&seen, &mut index, has("dir/new.md"));
    // A folder made while watching is watched too, with what was put in it at once.
    write(&s.root, "made/deep/c.md", "c");
    until(&seen, &mut index, has("made/deep/c.md"));
    std::thread::sleep(Duration::from_millis(200));
    write(&s.root, "made/deep/d.md", "d");
    until(&seen, &mut index, has("made/deep/d.md"));
    // A save through the vault, a move, a folder that goes.
    s.vault.write(&path("a.md"), b"# Another\n").unwrap();
    until(&seen, &mut index, |i| i.note(&path("a.md")).unwrap().title == "Another");
    fs::rename(s.root.join("made"), s.root.join("moved")).unwrap();
    until(&seen, &mut index, |i| {
        i.note(&path("moved/deep/d.md")).is_some() && i.note(&path("made/deep/d.md")).is_none()
    });
    write(&s.root, "moved/deep/e.md", "e");
    until(&seen, &mut index, has("moved/deep/e.md"));
    fs::remove_dir_all(s.root.join("moved")).unwrap();
    until(&seen, &mut index, |i| i.in_folder(&path("moved")).is_empty());
    let dump = index.dump();
    index.rebuild().unwrap();
    assert_eq!(index.dump(), dump);
    drop(watching);
}

#[cfg(target_os = "linux")]
#[test]
fn a_folder_that_refuses_does_not_stop_the_watch() {
    use std::os::unix::fs::PermissionsExt;
    let s = small("watch-closed", &[("a.md", "a"), ("closed/b.md", "b"), ("open/c.md", "c")]);
    let mode = |m| fs::set_permissions(s.root.join("closed"), fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    let enforced = fs::read_dir(s.root.join("closed")).is_err();
    let (tell, seen) = channel();
    let watching = watch(&s.vault, &[], move |what| tell.send(what).unwrap()).unwrap();
    let missed = watching.missed();
    write(&s.root, "open/d.md", "d");
    let told = seen.recv_timeout(Duration::from_secs(20));
    mode(0o755);
    assert!(matches!(told, Ok(Seen::Paths(p)) if p.contains(&path("open/d.md"))));
    if enforced {
        assert_eq!(missed, 1);
    }
}

/// The settings of the library are in a hidden folder, which the index knows nothing of and which may not be
/// there yet.
#[test]
fn a_file_asked_for_is_told_although_hidden() {
    let settings = path(".stacks/library.json");
    let paths = |told| match told {
        Ok(Seen::Paths(paths)) => paths,
        Ok(Seen::Lost) => panic!("events were lost"),
        Err(_) => Vec::new(),
    };
    for there in [false, true] {
        let s = small("watch-also", &[("a.md", "a")]);
        if there {
            write(&s.root, ".stacks/library.json", "{}");
        }
        let (tell, seen) = channel();
        let also = std::slice::from_ref(&settings);
        let _watching = watch(&s.vault, also, move |what| tell.send(what).unwrap()).unwrap();
        for text in ["{ }", "{  }"] {
            // Written beside, then put in place, as the app does; what else is in the folder is not told.
            write(&s.root, ".stacks/other.txt", text);
            write(&s.root, ".stacks/.stacks-1-1.tmp", text);
            fs::rename(s.root.join(".stacks/.stacks-1-1.tmp"), s.root.join(".stacks/library.json")).unwrap();
            let mut told = Vec::new();
            let start = Instant::now();
            while !told.contains(&settings) {
                assert!(start.elapsed() < Duration::from_secs(20), "{there} {text}: only {told:?}");
                told.extend(paths(seen.recv_timeout(Duration::from_millis(200))));
            }
            while let Ok(more) = seen.recv_timeout(Duration::from_millis(300)) {
                told.extend(paths(Ok(more)));
            }
            // A Mac also tells of what was written just before the watch: the making of this vault.
            assert!(told.iter().all(|p| *p == settings || !p.is_hidden()), "{there} {text}: {told:?}");
        }
    }
}
