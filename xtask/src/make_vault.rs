//! A vault of invented notes, the same for the same seed: folders, links, tags, properties, reference
//! notes in the library's format, and the awkward files a real vault collects.

use std::{fmt::Write, fs, io, path::Path};

pub struct Plan {
    pub notes: u64,
    pub refs: u64,
    pub seed: u64,
}

const WORDS: &[&str] = &[
    "river", "harbour", "stone", "lantern", "orchard", "ledger", "meadow", "signal", "copper", "winter", "thread",
    "margin", "bridge", "quiet", "harvest", "compass", "paper", "island", "engine", "garden", "window", "station",
    "letter", "market", "timber", "valley", "candle", "anchor", "summit", "ribbon", "mirror", "saddle", "canvas",
    "pepper", "cobalt", "ferry", "glacier", "hollow", "juniper", "kettle",
];
const LINKING: &[&str] =
    &["the", "a", "of", "and", "with", "under", "near", "after", "before", "into", "over", "without", "for", "from"];
const TAGS: &[&str] = &["method", "history", "field/coast", "field/upland", "draft", "question", "weather", "craft"];
const FAMILIES: &[&str] = &["Alder", "Birch", "Cedar", "Dunn", "Ember", "Fenn", "Gale", "Hollis", "Innes", "Juno"];
const GIVEN: &[&str] = &["Ada", "Ben", "Cleo", "Dov", "Edda", "Finn", "Greta", "Hugo", "Ines", "Jonas"];
const STATUS: &[&str] = &["queued", "reading", "reviewing", "processed", "shelved"];

/// SplitMix64: small, and the same on every machine.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len() as u64) as usize]
    }
}

/// Fills `dir`, which must be empty or absent, and says how many files it wrote.
pub fn write(dir: &Path, plan: &Plan) -> io::Result<u64> {
    if fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the folder is not empty"));
    }
    let mut random = Random(plan.seed);
    let mut files = 0;
    let mut put = |path: &str, text: &str| {
        let path = dir.join(path);
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        files += 1;
        fs::write(path, text)
    };
    let plain = plan.notes.saturating_sub(plan.refs);
    for i in 0..plain {
        let text = note(&mut random, i, plain, plan.refs);
        // Twenty notes come from Windows.
        let text = if i.is_multiple_of((plain / 20).max(1)) { text.replace('\n', "\r\n") } else { text };
        put(&note_path(i), &text)?;
    }
    for i in 0..plan.refs {
        put(&format!("References/{}.md", citekey(i)), &reference(&mut random, i))?;
    }
    put("Long note.md", &long_note(&mut random))?;
    put("Library.base", BASE)?;
    put(".obsidian/app.json", "{\n  \"alwaysUpdateLinks\": true\n}")?;
    put(".obsidian/daily-notes.json", "{\n  \"folder\": \"Journal\",\n  \"format\": \"YYYY-MM-DD\"\n}")?;
    Ok(files)
}

fn title(i: u64) -> String {
    let word = |n: u64| WORDS[(n % WORDS.len() as u64) as usize];
    format!("{} {} {i}", word(i), word(i / 7 + 11))
}

fn note_path(i: u64) -> String {
    format!(
        "{}/{}/{}.md",
        ["Projects", "Areas", "Notes", "Archive"][(i % 4) as usize],
        WORDS[(i % 37) as usize],
        title(i)
    )
}

fn citekey(i: u64) -> String {
    let word = |n: u64| WORDS[(n % WORDS.len() as u64) as usize];
    format!("{}{}{}{}n{i}", FAMILIES[(i % 10) as usize].to_lowercase(), word(i), word(i / 3 + 5), 1950 + i % 76)
}

fn sentence(random: &mut Random) -> String {
    let mut out = String::new();
    for n in 0..8 + random.below(10) {
        let word = if n % 2 == 0 { random.pick(LINKING) } else { random.pick(WORDS) };
        let _ = write!(out, "{}{word}", if n == 0 { "" } else { " " });
    }
    out[..1].make_ascii_uppercase();
    out + "."
}

/// A note of about 1,500 characters, with some eight links.
fn note(random: &mut Random, i: u64, notes: u64, refs: u64) -> String {
    let mut out = String::new();
    if i.is_multiple_of(3) {
        let _ = write!(out, "---\ntags: [{}]\nrating: {}\n---\n", random.pick(TAGS), random.below(5) + 1);
    }
    let _ = write!(out, "# {}\n\n", title(i));
    for section in 0..4 {
        if section > 0 {
            let _ = write!(out, "## {}\n\n", random.pick(WORDS));
        }
        for _ in 0..3 {
            let _ = write!(out, "{} ", sentence(random));
        }
        let (a, b) = (random.below(notes), random.below(notes));
        let _ = write!(out, "See [[{}]] and [[{}|that note]]", title(a), title(b));
        if section == 2 && refs > 0 {
            let _ = write!(out, ", and [[{}]]", citekey(random.below(refs)));
        }
        let _ = write!(out, ". #{}\n\n", random.pick(TAGS));
    }
    out
}

/// A reference note as the library writes it: see `docs/library-format.md`.
fn reference(random: &mut Random, i: u64) -> String {
    let (key, year) = (citekey(i), 1950 + i % 76);
    let author = format!("{} {}", random.pick(GIVEN), FAMILIES[(i % 10) as usize]);
    let title = format!("The {} {} of {}", random.pick(WORDS), random.pick(WORDS), title(i));
    let mut out = format!(
        "---\ncitekey: {key}\ntype: {}\ntitle: {title}\nauthors:\n  - \"[[{author}]]\"\nyear: {year}\npublisher: {} Press\n",
        ["book", "article-journal", "chapter", "webpage"][(i % 4) as usize],
        random.pick(FAMILIES),
    );
    let _ = write!(
        out,
        "doi: 10.5555/{key}\nurl: https://example.org/{key}\nstatus: {}\nadded: 2026-01-{:02}\nattachments: []\n---\n",
        random.pick(STATUS),
        i % 28 + 1
    );
    let _ = write!(out, "# {title}\n\n{} {}\n", sentence(random), sentence(random));
    out
}

/// Five thousand lines, to type in.
fn long_note(random: &mut Random) -> String {
    let mut out = String::from("# Long note\n");
    for line in 1..5_000 {
        match line % 25 {
            0 => {
                let _ = writeln!(out, "## Part {}", line / 25);
            }
            7 => {
                let _ =
                    writeln!(out, "- [ ] {} **{}** and `{}`", sentence(random), random.pick(WORDS), random.pick(WORDS));
            }
            1 | 24 => out.push('\n'),
            _ => {
                let _ = writeln!(out, "{}", sentence(random));
            }
        }
    }
    out
}

const BASE: &str = r#"filters:
  and:
    - file.inFolder("References")
properties:
  note.title:
    displayName: Title
  note.authors:
    displayName: Authors
views:
  - type: table
    name: All
    order:
      - file.name
      - note.title
      - note.authors
      - note.year
      - note.status
    sort:
      - property: note.year
        direction: DESC
  - type: table
    name: To read
    filters:
      and:
        - status == "queued"
    order:
      - file.name
      - note.title
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_vault() {
        let root = std::env::temp_dir().join(format!("stacks-xtask-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let plan = Plan { notes: 60, refs: 20, seed: 7 };
        for name in ["a", "b"] {
            assert_eq!(write(&root.join(name), &plan).unwrap(), 64);
        }
        let read = |name: &str, path: &str| fs::read_to_string(root.join(name).join(path)).unwrap();
        for path in [note_path(0), note_path(39), "Long note.md".into(), format!("References/{}.md", citekey(19))] {
            assert_eq!(read("a", &path), read("b", &path));
        }
        assert_eq!(read("a", "Long note.md").lines().count(), 5_000);
        assert!(read("a", &note_path(2)).contains("\r\n"));
        // A folder with something in it is left alone.
        assert!(write(&root.join("a"), &plan).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
