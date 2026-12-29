//! What a view costs on 21,000 notes. Not part of the usual run:
//! `cargo nextest run -p query --release --run-ignored only --no-capture`.

use std::time::Instant;

use logic::base::{StarterBase, parse_base, starter_base};
use platform::scratch::TempDir;
use query::View;
use store::{Index, Vault, VaultPath};

const NOTES: usize = 21_000;
/// How many of them are the library.
const SOURCES: usize = 3_000;
/// The plan's, for every note of a big vault.
const BUDGET: f64 = 100.;

#[test]
#[ignore = "a measure, run by hand in release"]
fn a_view_of_21_000_notes_stays_within_the_budget() {
    let (root, cache) = (TempDir::new("query-bench"), TempDir::new("query-bench-cache"));
    let vault = Vault::open(&root).unwrap();
    for n in 0..NOTES {
        let status = ["queued", "reading", "read", "shelved"][n % 4];
        let text = format!(
            "---\ntitle: Étude numéro {n}\nauthors: [\"[[Author {}]]\", Other {}]\nyear: {}\ntype: article\nstatus: {status}\ncitekey: key{n}\nattachments: [\"[[Note {}]]\"]\nadded: 2026-0{}-11\ntags: [t{}, library]\n---\n# {n}\n",
            n % 900,
            n % 77,
            1900 + n % 126,
            n / 2,
            1 + n % 9,
            n % 50
        );
        let folder = if n < SOURCES { "Refs/Library" } else { "Refs" };
        let path = VaultPath::new(&format!("{folder}/{}/Note {n}.md", n % 200)).unwrap();
        vault.create(&path, text.as_bytes()).unwrap();
    }
    let index = Index::open(&vault, &cache).unwrap();
    let columns = "order: [formula.name, authors, year, type, status, citekey, added]";
    let base = parse_base(&format!(
        "filters: {{and: ['file.inFolder(\"Refs\")', 'file.hasProperty(\"citekey\")']}}
formulas: {{name: 'file.asLink(title)'}}
views:
  - {{name: all, {columns}, sort: [{{property: year, direction: DESC}}, {{property: formula.name}}]}}
  - {{name: grouped, {columns}, groupBy: {{property: status}}}}
  - {{name: few, {columns}, filters: 'status == \"reading\" && year > 2000'}}
  - {{name: tags, order: [file.name, file.tags, file.mtime], filters: 'file.hasTag(\"library\")'}}"
    ))
    .unwrap();
    // The library's own list, which finds a file for every source.
    let formats = ["pdf".to_string(), "epub".to_string()];
    let own = StarterBase { folder: "Refs/Library", fields: &[], statuses: &[], formats: &formats, legacy_pdf: "pdf" };
    let own = parse_base(&starter_base(&own)).unwrap();
    let views = base.views.iter().enumerate().map(|(n, view)| (&base, n, view)).chain([(&own, 0, &own.views[0])]);
    for (base, n, view) in views {
        // The first asks the disk; a reader comes back to the same pages.
        let mut times: Vec<f64> = Vec::new();
        let mut found = Default::default();
        for _ in 0..5 {
            let start = Instant::now();
            let rows = View::new(base, n, None).rows(&index);
            times.push(start.elapsed().as_secs_f64() * 1000.);
            found = rows;
        }
        let start = Instant::now();
        let lines = found.lines("etude 77").len();
        let filtering = start.elapsed().as_secs_f64() * 1000.;
        println!("{:<8} {:>6} rows {times:>6.1?} ms, typed filter {filtering:.1} ms ({lines})", view.name, found.total);
        assert!(times[1..].iter().copied().fold(f64::MAX, f64::min) < BUDGET);
    }
}
