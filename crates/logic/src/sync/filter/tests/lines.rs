//! One line at a time: what it matches, and what is refused.

use super::*;

/// Each pattern, what it matches, and what it does not. Unlike git, `a` and `A` are one letter.
#[test]
fn a_pattern_matches_as_in_gitignore() {
    let table: &[(&str, &[&str], &[&str])] = &[
        ("*.tmp", &["a.tmp", "b/c/.tmp", "x.tmp/in it.md", "a.TMP"], &["a.tmp2", "tmp"]),
        ("/Top only", &["Top only", "Top only/a.md"], &["b/Top only", "Top only.md"]),
        ("dir/", &["dir/a", "b/dir/c/d"], &["dir", "b/dir", "dirs/a", "my dir/a"]),
        ("/dir/", &["dir/a"], &["dir", "b/dir/a"]),
        ("dir", &["dir", "b/dir", "b/dir/c"], &["dirs", "adir/b"]),
        ("a/b", &["a/b", "a/b/c/d"], &["z/a/b", "a/bc", "a"]),
        ("a/b/", &["a/b/c"], &["a/b", "z/a/b/c"]),
        ("a/**/b", &["a/b", "a/x/b", "a/x/y/b/z"], &["a/xb", "z/a/b", "ab", "a/x/c"]),
        ("**/b", &["b", "a/b", "a/b/c"], &["ab", "a/bc"]),
        ("**/a/b", &["a/b", "z/a/b"], &["z/a", "a/z/b"]),
        ("a/**", &["a/b", "a/b/c"], &["a", "b/a/c", "ab/c"]),
        ("a/*", &["a/b", "a/b/c"], &["a", "b/a/c"]),
        ("a/*/", &["a/b/c", "a/b/c/d"], &["a", "a/b"]),
        ("a/**/", &["a/b/c", "a/b/c/d"], &["a", "a/b"]),
        ("*", &["a", ".b", "a/b"], &[]),
        ("**", &["a", "a/b"], &[]),
        ("/**", &["a", "a/b"], &[]),
        ("/*", &["a", "a/b"], &[]),
        ("*/", &["a/b"], &["a"]),
        ("/*.md", &["a.md", "a.md/b"], &["b/a.md"]),
        ("a*c/d", &["ac/d", "abbc/d"], &["ab/c/d"]),
        ("a**c", &["ac", "abc", "z/abbc"], &["a/c"]),
        ("a?c", &["abc", "aéc", "a\u{1f600}c"], &["ac", "a/c", "abbc"]),
        ("[ab].md", &["a.md", "z/b.md"], &["c.md", "ab.md"]),
        ("[a-c-].md", &["b.md", "-.md"], &["d.md"]),
        ("[!a-c].md", &["d.md", "é.md"], &["a.md", "b.md"]),
        ("[^a].md", &["d.md"], &["a.md"]),
        ("[]x].md", &["].md", "x.md"], &["[.md"]),
        ("a[!b]c", &["axc"], &["a/c", "abc"]),
        ("a[.-0]c", &["a.c", "a0c"], &["a/c"]),
        ("[&&~^-].md", &["&.md", "^.md", "-.md"], &["a.md"]),
        ("[é-ü].md", &["é.md", "ü.md"], &["è.md", "a.md", "Ã.md"]),
        ("\\[a\\].md", &["[a].md"], &["a.md"]),
        ("\\*", &["*", "a/*/b"], &["a"]),
        ("\\#a", &["#a"], &["a"]),
        ("\\!a", &["!a"], &["a"]),
        ("a.b+(c)|$^", &["a.b+(c)|$^"], &["aab+(c)|$^", "a.bb(c)"]),
        ("~$*", &["~$report.docx"], &["report.docx", "~report"]),
        ("a:b", &["z/a:b"], &["a"]),
        ("Été", &["Été/a.md", "E\u{301}te\u{301}", "été"], &["Ete"]),
        ("E\u{301}te\u{301}/", &["Été/a.md"], &["Été"]),
        ("日本*", &["日本語.md"], &["日曜.md"]),
        ("Mes notes", &["Mes notes/a.md"], &["Mes", "notes"]),
    ];
    for (pattern, yes, no) in table {
        for p in *yes {
            assert!(!synced(&[pattern], p), "{pattern:?} leaves out {p:?}");
            // `!` matches exactly the same.
            assert!(synced(&["*", &format!("!{pattern}")], p), "!{pattern:?} brings back {p:?}");
        }
        for p in *no {
            assert!(synced(&[pattern], p), "{pattern:?} lets {p:?} through");
            assert!(!synced(&["*", &format!("!{pattern}")], p), "!{pattern:?} leaves {p:?} out");
        }
    }
}

#[test]
fn spaces_around_a_line_are_dropped_unless_escaped() {
    for line in ["draft", "draft  ", "  draft", "draft\t", "draft\r", "draft\r\n"] {
        assert!(!synced(&[line], "draft"), "{line:?}");
        assert!(synced(&[line], "draft "), "{line:?}");
    }
    assert!(!synced(&["draft\\ "], "draft ") && synced(&["draft\\ "], "draft"));
    assert!(!synced(&["draft\\   "], "draft "));
    assert!(!synced(&["\\ draft"], " draft") && synced(&["\\ draft"], "draft"));
    assert!(synced(&["*", "! draft "], "draft"));
    assert!(!synced(&["Notes/ "], "Notes/a.md"));
}

#[test]
fn a_line_that_means_nothing_is_refused_with_its_reason() {
    let bad = [
        "type:",
        "type:notes",
        "type:note,pdf",
        "ext:",
        "ext:.",
        "ext:tar.gz",
        "ext:mp4,mov",
        "ext:*",
        "larger:",
        "larger:50",
        "larger:MB",
        "larger:-1MB",
        "larger:1.2.3MB",
        "larger:50MiB",
        "larger:.B",
        "larger:1e3B",
        "larger:infB",
        "[a",
        "a[",
        "[]",
        "[!]",
        "[b-a]",
        "a\\",
        "[a\\",
        "[[:alpha:]]",
        "[a/b]",
        "a\\b",
        "Notes\\Été",
        "*.{jpg,png}",
        "{x",
        "!",
        "! ",
        "/",
        "//",
        "a//b",
        "./a",
        "../a",
        "a/../b",
        "a/.",
        "a\nb",
        "a\0",
    ];
    for line in bad {
        let e = Rules::parse(["*.ok", line, "*.ok"]).expect_err(line);
        assert_eq!(e.line, line);
        assert!(!e.why.is_empty() && e.to_string().contains(e.why) && e.to_string().contains(line), "{e}");
    }
    let said = || Rules::parse(["type:notes"]).unwrap_err().to_string();
    assert_eq!(crate::lang::in_english(said), "\"type:notes\": the types are note, pdf, image, media and other");
    // The longest there are, and the heaviest to match.
    let longest = ["?".repeat(1000), "[!é]".repeat(250), "[é-ü]".repeat(200), "a/".repeat(50), "**/a/".repeat(25)];
    for long in &longest {
        assert!(Rules::parse([long]).is_ok(), "{long}");
    }
    assert!(Rules::parse(longest).is_ok());
    for long in ["?".repeat(1001), "a/".repeat(51)] {
        assert!(Rules::parse([long]).is_err());
    }
}
