use std::time::{Duration, Instant};

use super::*;

mod lines;

fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

fn rules(lines: &[&str]) -> Rules {
    Rules::parse(lines).unwrap_or_else(|e| panic!("{e}"))
}

fn synced(lines: &[&str], p: &str) -> bool {
    rules(lines).judge(&path(p), 0) == Verdict::Synced
}

#[test]
fn the_last_line_that_matches_decides() {
    let lines = ["*.pdf", "!keep.pdf", "/Secret/", "# a comment", "", "   ", "!/Secret/open.pdf"];
    for (p, line) in [
        ("a.pdf", Some("*.pdf")),
        ("b/keep.pdf", None),
        ("a.md", None),
        ("Secret/keep.pdf", Some("/Secret/")),
        ("Secret/open.pdf", None),
        ("Secret/a.md", Some("/Secret/")),
        ("# a comment", None),
    ] {
        let rules = rules(&lines);
        assert_eq!(rules.judge(&path(p), 0), line.map_or(Verdict::Synced, Verdict::LeftOut), "{p}");
    }
    assert!(!synced(&["!a.md", "*.md"], "a.md"));
    assert!(!synced(&["*.md", "!a.md", "*.md"], "a.md"));
}

#[test]
fn only_what_is_brought_back_is_synced_when_the_rest_is_left_out() {
    let lines = ["*", "!Notes/", "!type:note", "larger:10MB"];
    assert!(synced(&lines, "a/b/c.md") && synced(&lines, "Notes/a.pdf") && !synced(&lines, "a/b/c.pdf"));
    assert_eq!(rules(&lines).judge(&path("Notes/a.pdf"), 10_000_001), Verdict::LeftOut("larger:10MB"));
}

#[test]
fn a_type_is_told_by_the_extension() {
    let table = [
        ("note", ["a.md", "b/c.MD"]),
        ("pdf", ["a.pdf", "a.PDF"]),
        ("image", ["a.png", "a.JPEG"]),
        ("media", ["a.mp4", "a.Mp3"]),
        ("other", ["a.zip", ".gitignore"]),
    ];
    for (kind, _) in table {
        for (other, files) in table {
            for p in files {
                assert_eq!(!synced(&[&format!("type:{kind}")], p), kind == other, "type:{kind} {p}");
                assert_eq!(!synced(&[&format!("Type: {}", kind.to_uppercase())], p), kind == other, "type:{kind} {p}");
            }
        }
    }
    for p in ["md", ".md", "a", "a.markdown"] {
        assert!(synced(&["type:note"], p) && !synced(&["type:other"], p), "{p}");
    }
    assert!(synced(&["type:media", "!ext:mp3"], "a.mp3"));
}

#[test]
fn an_extension_ignores_case() {
    for line in ["ext:mp4", "EXT:MP4", "ext:.mp4", "ext: mp4 "] {
        assert!(!synced(&[line], "a/b.Mp4") && synced(&[line], "mp4") && synced(&[line], "b.mp4.md"), "{line}");
    }
    assert!(!synced(&["ext:É"], "a.é"));
}

#[test]
fn a_size_is_a_limit_not_passed() {
    for (line, most) in [
        ("larger:50MB", 50_000_000),
        ("larger: 50 mb", 50_000_000),
        ("LARGER:1.5GB", 1_500_000_000),
        ("larger:2KB", 2000),
        ("larger:7B", 7),
        ("larger:0B", 0),
    ] {
        let rules = rules(&[line]);
        assert_eq!(rules.judge(&path("a"), most), Verdict::Synced, "{line}");
        assert_eq!(rules.judge(&path("a"), most + 1), Verdict::LeftOut(line));
    }
    assert!(rules(&["larger:99999999999999999999GB"]).judge(&path("a"), u64::MAX) == Verdict::Synced);
}

#[test]
fn the_defaults_are_lines_like_any_other() {
    let defaults = rules(&DEFAULTS);
    assert_eq!(defaults.lines(), Rules::defaults());
    for p in [
        ".git/HEAD",
        ".git",
        "sub/.git/config",
        ".trash/a.md",
        ".obsidian/app.json",
        ".stacks-12-3.tmp",
        "a/b.tmp",
        "~$a.docx",
        ".~lock.a.odt#",
        ".a.md.swp",
        "a/.DS_Store",
        "Thumbs.db",
        "a/desktop.ini",
        // The same folders on a disk that ignores letters, and git would run what it finds there.
        ".GIT/config",
        "sub/.Obsidian/plugins/x/main.js",
    ] {
        assert!(matches!(defaults.judge(&path(p), 1), Verdict::LeftOut(_)), "{p}");
    }
    for p in ["a.md", ".gitignore", ".stacks/library.json", "git/a.md", ".github/a.yml", "Trash/a.md"] {
        assert_eq!(defaults.judge(&path(p), 1), Verdict::Synced, "{p}");
    }
    for folder in [".git", ".git/objects", ".trash", "sub/.obsidian"] {
        assert!(defaults.prunes(&path(folder)), "{folder}");
        assert!(!rules(&[]).prunes(&path(folder)));
    }
    // Without its line, a folder is like any other.
    let open = Rules::parse(Rules::defaults().iter().filter(|line| *line != ".git")).unwrap();
    assert!(open.judge(&path(".git/HEAD"), 1) == Verdict::Synced && !open.prunes(&path(".git")));
}

#[test]
fn a_folder_is_skipped_only_if_nothing_in_it_can_come_back() {
    let table: &[(&[&str], &str, bool)] = &[
        (&["dir/"], "dir", true),
        (&["dir/"], "a/dir/b", true),
        (&["dir/"], "a", false),
        (&["dir/"], "", false),
        (&["dir"], "dir", true),
        (&["a/*"], "a", true),
        (&["a/**"], "a", true),
        (&["a/**"], "a/b/c", true),
        (&["a/*/"], "a", false),
        (&["a/*/"], "a/b", true),
        (&["a/?"], "a", false),
        (&["a/?"], "a/x", true),
        (&["a/x"], "a", false),
        (&["a/*x"], "a", false),
        (&["*.md"], "a", false),
        (&["a/**/b"], "a", false),
        (&["a/**/b"], "a/c/b/d", true),
        (&["*"], "a", true),
        (&["*"], "", true),
        (&["*/"], "", false),
        // By something else than a path, never.
        (&["type:note", "type:pdf", "type:image", "type:media", "type:other"], "a", false),
        (&["larger:0B"], "a", false),
        // A line before does not bring back.
        (&["!*.md", "dir/"], "dir", true),
        (&["!type:note", "dir/"], "dir", true),
        // A later one may, as far as it can be told.
        (&["dir/", "!*.md"], "dir", false),
        (&["dir/", "!type:note"], "dir", false),
        (&["dir/", "!ext:md"], "dir", false),
        (&["dir/", "!larger:5MB"], "dir", false),
        (&["dir/", "!keep/"], "dir/sub", false),
        (&["dir/", "!**/keep"], "dir", false),
        (&["dir/", "!/dir/a/b.md"], "dir", false),
        (&["dir/", "!/dir/a/b.md"], "dir/a", false),
        (&["dir/", "!/dir/a/b.md"], "dir/c", true),
        (&["dir/", "!/dir/a/b.md"], "dir/a/c", true),
        (&["dir/", "!/dir/a/b.md"], "x/dir", true),
        (&["dir/", "!/dir/a/"], "dir/a/b", false),
        (&["dir/", "!/dir/a/"], "dir/ab", true),
        (&["dir/", "!/dir/*/b"], "dir/a", false),
        (&["dir/", "!/dir/x*/b"], "dir/a", true),
        (&["dir/", "!dir/**/b"], "dir/a/c", false),
        (&["dir/", "!dir/**/b"], "x/dir", true),
        (&["dir/", "!/dir"], "dir", false),
        (&["dir/", "!/other/"], "dir", true),
        (&["*", "!/Notes/"], "", false),
        (&["*", "!/Notes/"], "Notes", false),
        (&["*", "!/Notes/"], "Other", true),
        // And be left out again after that.
        (&["dir/", "!*.md", "dir/"], "dir", true),
        (&["dir/", "!/dir/a/", "/dir/a/b/"], "dir/a/b", true),
        (&["Été/", "!/Été/é?/"], "Été/éà", false),
        (&["Été/", "!/Été/é?/"], "Été/a", true),
    ];
    for (lines, folder, skipped) in table {
        assert_eq!(rules(lines).prunes(&path(folder)), *skipped, "{lines:?} {folder:?}");
    }
}

/// Every pair and triple of these lines, against every path of a small tree: a folder that is skipped holds nothing
/// that is synced, and the verdict is the one reached by reading the lines one by one.
#[test]
fn skipping_a_folder_never_hides_a_synced_file() {
    let lines = [
        "a/",
        "!a/",
        "/a/b",
        "!/a/b",
        "a/**/c.md",
        "!a/**/c.md",
        "*",
        "!*.md",
        "!b",
        "!/a/b/c.md",
        "a/*",
        "!/*/b/",
        "**/b/*",
        "type:note",
        "!type:note",
        "!/a/?/*.pdf",
        "[!b]/",
        "!**/b/",
    ];
    let names = ["a", "b", "c.md", "d.pdf"];
    let mut paths = vec![String::new()];
    for _ in 0..3 {
        let deeper: Vec<String> =
            paths.iter().flat_map(|p| names.map(|n| format!("{p}/{n}").trim_start_matches('/').to_string())).collect();
        paths.extend(deeper);
    }
    paths.sort();
    paths.dedup();
    let paths: Vec<VaultPath> = paths.iter().map(|p| path(p)).collect();
    let singles: Vec<Rules> = lines.iter().map(|line| rules(&[line.trim_start_matches('!')])).collect();
    let alone: Vec<Vec<bool>> =
        singles.iter().map(|r| paths.iter().map(|p| r.judge(p, 1) != Verdict::Synced).collect()).collect();
    for i in 0..lines.len() {
        for j in 0..lines.len() {
            for k in [None, Some((i * 7 + j * 5 + 3) % lines.len())] {
                let picked: Vec<usize> = [Some(i), Some(j), k].into_iter().flatten().collect();
                let list: Vec<&str> = picked.iter().map(|n| lines[*n]).collect();
                let rules = rules(&list);
                let skipped: Vec<&VaultPath> = paths.iter().filter(|p| rules.prunes(p)).collect();
                for (n, p) in paths.iter().enumerate().filter(|(_, p)| !p.is_root()) {
                    let last = picked.iter().rev().find(|line| alone[**line][n]);
                    let out = last.is_some_and(|line| !lines[*line].starts_with('!'));
                    assert_eq!(rules.judge(p, 1) != Verdict::Synced, out, "{list:?} {p}");
                    let hidden = skipped.iter().find(|f| p.is_in(f) && p != **f);
                    assert!(out || hidden.is_none(), "{list:?} skips {hidden:?}, which holds {p}");
                }
            }
        }
    }
}

#[test]
fn the_lines_are_kept_as_they_were_written() {
    let lines = ["# mine", "", " *.tmp ", "!a"];
    let read = rules(&lines);
    assert_eq!(read.lines(), lines);
    assert_eq!(read, read.clone());
    assert_ne!(read, rules(&["*.tmp", "!a"]));
    assert_eq!(read.judge(&path("x.tmp"), 0), Verdict::LeftOut(" *.tmp "));
    assert_eq!(rules(&[]).judge(&path("x.tmp"), 0), Verdict::Synced);
}

/// A pass judges every file of a large vault, several times a minute.
#[test]
fn a_large_vault_is_judged_in_a_moment() {
    let mut lines = Rules::defaults();
    lines.extend((0..10).map(|i| format!("/Projets {i}/**/brouillons/*.v?")));
    lines.extend((0..10).map(|i| format!("Archive {i}/")));
    lines.extend(
        ["type:media", "ext:iso", "larger:50MB", "!*.keep", "[A-F]*.bak", "!/Cours/*/é*.pdf"].map(String::from),
    );
    lines.extend(["a/**/b/**/c", "!Journal/**", "*~"].map(String::from));
    assert_eq!(lines.len(), 40);
    let rules = Rules::parse(&lines).unwrap();
    let paths: Vec<VaultPath> = (0..25_000)
        .map(|i| path(&format!("Projets {}/Année {}/brouillons/Une note assez longue {i}.md", i % 13, i % 97)))
        .collect();
    // The fastest of three: other tests run at the same time.
    let took = (0..3).map(|_| {
        let start = Instant::now();
        assert!(paths.iter().all(|p| rules.judge(p, 1000) == Verdict::Synced));
        start.elapsed()
    });
    let took = took.min().unwrap();
    println!("25,000 paths: {took:?}");
    assert!(took < Duration::from_millis(700), "{took:?}");
}
