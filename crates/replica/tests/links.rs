//! A link, which sync does not follow, where a file or a folder of the vault should be.

// The tests play the user.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)]

mod common;

use std::{fs, os::unix::fs::symlink};

use common::{pair, until};
use futures::executor::block_on;
use logic::path::VaultPath;
use platform::{config::isolate, scratch::TempDir};
use replica::{
    live::{Live, Phase},
    setup,
};
use sync::engine::Ask;

/// Something that is no file has the name of one that comes: it stays, and the user is told.
#[test]
fn a_link_in_the_way_of_a_file_is_told() {
    let dir = TempDir::new("live-link");
    let _home = isolate(&dir);
    let (first, second) = pair(&dir);
    fs::write(first.root.join("a.md"), "a note").unwrap();
    fs::write(dir.join("else.md"), "elsewhere").unwrap();
    symlink(dir.join("else.md"), second.root.join("a.md")).unwrap();
    let (mut desk, mut lap) = (setup::open(&first).unwrap().engine, setup::open(&second).unwrap().engine);
    block_on(desk.pass(&Ask::everything())).unwrap();
    let report = block_on(lap.pass(&Ask::everything())).unwrap();
    assert_eq!((report.problems.len(), report.again.len()), (1, 0), "{report:?}");
    assert!(second.root.join("a.md").is_symlink());
}

/// It is in the vault under that name, and nowhere else: it must not go to the trash here.
#[test]
fn a_file_keeps_its_name_while_a_link_has_the_new_one() {
    let dir = TempDir::new("link-moved");
    let _home = isolate(&dir);
    let (first, second) = pair(&dir);
    let (mut desk, mut lap) = (setup::open(&first).unwrap().engine, setup::open(&second).unwrap().engine);
    let (old, new) = (second.root.join("a.md"), second.root.join("b.md"));
    fs::write(first.root.join("a.md"), "a note").unwrap();
    block_on(desk.pass(&Ask::everything())).unwrap();
    block_on(lap.pass(&Ask::everything())).unwrap();
    symlink(dir.join("nowhere"), &new).unwrap();
    fs::rename(first.root.join("a.md"), first.root.join("b.md")).unwrap();
    block_on(desk.pass(&Ask::everything())).unwrap();
    for ask in [Ask::everything(), Ask::some(Vec::new()), Ask::everything()] {
        block_on(lap.pass(&ask)).unwrap();
        assert!(old.is_file() && new.is_symlink());
    }
    fs::remove_file(&new).unwrap();
    block_on(lap.pass(&Ask::some(vec![VaultPath::new("b.md").unwrap()]))).unwrap();
    assert!(!old.exists() && fs::read_to_string(&new).unwrap() == "a note");
}

/// The link is told for the file that is to come, not for the one that is gone; and no more once it is removed.
#[test]
fn a_link_in_the_place_of_a_folder_is_told_until_it_goes() {
    let dir = TempDir::new("link-folder");
    let _home = isolate(&dir);
    let (first, second) = pair(&dir);
    let mut desk = setup::open(&first).unwrap().engine;
    fs::create_dir(first.root.join("dir")).unwrap();
    fs::write(first.root.join("dir/gone.md"), "gone").unwrap();
    fs::write(first.root.join("dir/a.md"), "a note").unwrap();
    block_on(desk.pass(&Ask::everything())).unwrap();
    fs::remove_file(first.root.join("dir/gone.md")).unwrap();
    block_on(desk.pass(&Ask::everything())).unwrap();
    fs::create_dir(dir.join("else")).unwrap();
    symlink(dir.join("else"), second.root.join("dir")).unwrap();
    let live = Live::start(&second, |_| ()).unwrap();
    until("the first pass", || live.status().phase == Phase::UpToDate);
    let told: Vec<_> = live.status().problems.iter().map(|problem| problem.path.to_string()).collect();
    assert_eq!(told, ["dir/a.md"]);
    fs::remove_file(second.root.join("dir")).unwrap();
    until("the file comes", || second.root.join("dir/a.md").is_file());
    until("nothing more is told", || live.status().problems.is_empty());
}
