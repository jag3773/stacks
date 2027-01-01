//! Times on a generated vault of 21,000 notes, against the budgets of the plan. Not part of the usual run:
//! `cargo nextest run -p store --release --run-ignored only --no-capture`.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::{fmt::Write, time::Instant};

use common::{Draw, path, touch, write};
use platform::scratch::TempDir;
use store::{Index, ScanPolicy, Vault, policy::Profile, walk::walk};

const NOTES: usize = 21_000;
const WORDS: [&str; 24] = [
    "harbour", "lamp", "keeper", "tide", "rope", "glass", "fog", "bell", "paint", "stairs", "letter", "storm", "oil",
    "brass", "chart", "rock", "boat", "north", "été", "ship", "night", "watch", "repair", "winter",
];

/// Notes of about 3 kB in 200 folders, each with a few links, tags and properties.
fn generate(root: &TempDir) {
    let mut draw = Draw(21_000);
    for n in 0..NOTES {
        let mut text = format!("---\ntags: [t{}, batch]\nrank: {n}\n---\n# Note {n}\n\n", n % 300);
        for _ in 0..12 {
            for _ in 0..35 {
                text.push_str(draw.pick(&WORDS));
                text.push(' ');
            }
            write!(text, "[[Note {}]]\n\n", draw.below(NOTES + 100)).unwrap();
        }
        write(root, &format!("dir{}/sub{}/Note {n}.md", n % 20, n % 10), text);
    }
}

fn timed<T>(what: &str, times: u32, mut work: impl FnMut() -> T) -> (T, f64) {
    let start = Instant::now();
    let mut last = work();
    for _ in 1..times {
        last = work();
    }
    let ms = start.elapsed().as_secs_f64() * 1000. / f64::from(times);
    println!("{what:.<42} {ms:>10.2} ms");
    (last, ms)
}

#[test]
#[ignore = "a measure, run by hand in release"]
fn a_vault_of_21_000_notes_stays_within_the_budgets() {
    let (root, cache) = (TempDir::new("bench"), TempDir::new("bench-cache"));
    generate(&root);
    let vault = Vault::open(&root).unwrap();
    timed("walk only", 3, || walk(&root, &ScanPolicy::new(Profile::Notes), &mut |_| {}));
    let rules = logic::sync::filter::Rules::parse(logic::sync::filter::Rules::defaults()).unwrap();
    timed("sync, all files looked at", 3, || assert_eq!(vault.find_files(&rules).files.len(), NOTES));
    let (mut index, _) = timed("first build", 1, || Index::open(&vault, &cache).unwrap());
    let size = std::fs::metadata(index.file()).unwrap().len() / 1_000_000;
    println!("{:.<42} {size:>10} MB", "database");
    let (stats, warm) = timed("warm refresh", 5, || index.refresh().unwrap());
    assert_eq!((stats.scanned as usize, stats.reparsed), (NOTES, 0));
    timed("open", 5, || Index::open(&vault, &cache).unwrap());
    let changed = path("dir3/sub3/Note 3.md");
    timed("apply, one note changed", 5, || {
        touch(&root.join(changed.as_str()), 5);
        write(&root, changed.as_str(), format!("# Changed\n[[Note 7]] {:?}\n", Instant::now()));
        index.apply(std::slice::from_ref(&changed)).unwrap();
    });
    timed("notes()", 5, || index.notes().len());
    timed("resolve, the first (names read)", 1, || index.resolve("Note 77", &changed));
    let (found, _) = timed("resolve", 1000, || index.resolve("Note 77", &changed));
    assert_eq!(found, Some(path("dir17/sub7/Note 77.md")));
    timed("backlinks", 100, || index.backlinks(&path("dir17/sub7/Note 77.md")).len());
    timed("all links resolved", 1, || index.all_links().len());
    let mut slowest = 0.;
    for query in ["Note 4242", "harbour lamp", "ete", "har", "t", "nothing-like-this", "chart"] {
        let (_, ms) = timed(&format!("search {query:?}, 50 results"), 5, || index.search(query, 50).len());
        slowest = f64::max(slowest, ms);
    }
    let big = "The keeper counts the ships, writes the weather and goes to bed. [[Note 5]] #count\n".repeat(25_000);
    write(&root, "Big.md", big);
    timed("apply, a note of 2 MB", 1, || index.apply(&[path("Big.md")]).unwrap());
    assert!(warm < 1000., "warm refresh: {warm} ms");
    assert!(slowest < 50., "search: {slowest} ms");
}
