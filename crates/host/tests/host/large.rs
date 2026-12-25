//! A vault of 21,000 notes, 3,000 of them references.

use std::time::Instant;

use library::{identifiers::detect_identifier, library::Added, metadata::types::ReferenceData};
use server::{json, serve};

use super::*;

const WORK: &str = r#"{"message": {"type": "book", "title": ["Tides"], "author": [{"family": "Quist"}],
    "issued": {"date-parts": [[2020]]}}}"#;

/// The time an add takes besides the network. The budget is that of the app as it is shipped (`--release`).
#[test]
fn adding_to_21_000_notes_takes_less_than_200_ms() {
    let (root, cache) = (TempDir::new("large"), TempDir::new("large-cache"));
    make_vault::write(&root, &make_vault::Plan { notes: 21_000, refs: 3_000, seed: 1 }).unwrap();
    let start = Instant::now();
    let index = VaultIndex::open_in(&root, &cache).unwrap();
    index.catch_up().unwrap();
    println!("index built in {:?}", start.elapsed());
    let d = Disk { root, index: Arc::new(index), _cache: cache };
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
    // Built without optimisation, the same work takes some three times longer: that run only catches a disaster.
    let budget = if cfg!(debug_assertions) { 1000 } else { 200 };
    assert!(best.as_millis() < budget, "{took:?}");
}
