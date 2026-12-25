//! A vault of 21,000 notes, 3,000 of them references.

use std::time::Instant;

use library::{
    identifiers::detect_identifier,
    library::Added,
    merge::{merge, plan_merge},
    metadata::types::ReferenceData,
    traits::VaultAccess,
};
use server::{json, serve};

use super::*;

const WORK: &str = r#"{"message": {"type": "book", "title": ["Tides"], "author": [{"family": "Quist"}],
    "issued": {"date-parts": [[2020]]}}}"#;

fn large() -> Disk {
    let (root, cache) = (TempDir::new("large"), TempDir::new("large-cache"));
    make_vault::write(&root, &make_vault::Plan { notes: 21_000, refs: 3_000, seed: 1 }).unwrap();
    let start = Instant::now();
    let index = VaultIndex::open_in(&root, &cache).unwrap();
    index.catch_up().unwrap();
    println!("index built in {:?}", start.elapsed());
    Disk { root, index: Arc::new(index), _cache: cache }
}

/// The time an add takes besides the network. The budget is that of the app as it is shipped (`--release`).
#[test]
fn adding_to_21_000_notes_takes_less_than_200_ms() {
    let d = large();
    let shelf = d.shelf(&serve(|_| json(WORK)));
    let data = block_on(shelf.look_up(&detect_identifier("10.5555/new").unwrap())).data.unwrap();
    let mut took = Vec::new();
    for n in 0..5 {
        let data = ReferenceData { doi: Some(format!("10.5555/new{n}")), title: format!("Tides {n}"), ..data.clone() };
        let start = Instant::now();
        let added = block_on(async { shelf.library.exclusive().await?.add(&data, "queued") }).unwrap();
        took.push(start.elapsed());
        assert!(matches!(added, Added::New(_)));
    }
    println!("added in {took:?}");
    // The first may pay for a cold cache; the machine may be busy: one quick add shows it can be.
    let best = took.iter().min().unwrap();
    // Built without optimisation, the same work takes some three times longer, and other tests run beside it: that
    // run only catches a disaster, such as a read of the whole vault for each note.
    let budget = if cfg!(debug_assertions) { 5000 } else { 200 };
    assert!(best.as_millis() < budget, "{took:?}");
}

/// An import or a merge does this hundreds of times.
#[test]
#[ignore = "a measure, run by hand in release"]
fn renames_and_merges_in_21_000_notes() {
    let d = large();
    let (vault, shelf) = (d.vault(), d.shelf(&server::empty()));
    let refs = vault.list(&path("References")).unwrap();
    let start = Instant::now();
    for (n, note) in refs[..RENAMES].iter().enumerate() {
        vault.rename_and_relink(note, &path(&format!("References/renamed{n}.md"))).unwrap();
    }
    println!("a rename: {:?}", start.elapsed() / RENAMES as u32);
    let refs = &refs[RENAMES..][..2 * MERGES];
    let start = Instant::now();
    let plans: Vec<_> = refs.chunks(2).map(|two| plan_merge(&shelf.library, &two[0], &two[1]).unwrap()).collect();
    println!("the plan of a merge: {:?}", start.elapsed() / MERGES as u32);
    let start = Instant::now();
    let done = block_on(async { merge(&shelf.library.exclusive().await.unwrap(), &plans) });
    println!("a merge: {:?}", start.elapsed() / MERGES as u32);
    assert_eq!((done.merged, done.stopped), (MERGES, None));
}

const RENAMES: usize = 30;
const MERGES: usize = 5;
