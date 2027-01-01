use std::path::Path;
use std::process::Command;
use std::{fs, iter};

const NOT_OURS: [&str; 3] = ["crates/library/src/csl/citeproc/", "tests/fixtures/", "Cargo.lock"];

pub fn check() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no repository")?;
    let listed = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !listed.status.success() {
        return Err(String::from_utf8_lossy(&listed.stderr).into_owned());
    }
    let names = String::from_utf8(listed.stdout).map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for name in names.split('\0').filter(|name| !NOT_OURS.iter().any(|part| name.contains(part))) {
        let Some(language) = Language::of(name) else { continue };
        let file = root.join(name);
        if !file.is_file() {
            continue;
        }
        let text = fs::read_to_string(&file).map_err(|e| format!("{name}: {e}"))?;
        found.extend(language.comments(&text).into_iter().map(|line| format!("{name}:{line}")));
    }
    match found.is_empty() {
        true => Ok(()),
        false => Err(format!("Comments are not allowed in the code (AGENTS.md, section 8):\n{}", found.join("\n"))),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Language {
    Rust,
    JavaScript,
    Sql,
    Hash,
    Toml,
    Inno,
}

impl Language {
    fn of(name: &str) -> Option<Self> {
        let file = name.rsplit('/').next()?;
        Some(match file.rsplit_once('.').map_or(file, |(_, end)| end) {
            "rs" => Self::Rust,
            "js" => Self::JavaScript,
            "sql" => Self::Sql,
            "sh" | "yml" | "yaml" | "Makefile" => Self::Hash,
            "toml" => Self::Toml,
            "iss" => Self::Inno,
            _ => return None,
        })
    }

    fn comments(self, text: &str) -> Vec<usize> {
        match self {
            Self::Rust => in_rust(text),
            Self::JavaScript => at_line_start(text, &["//", "/*"]),
            Self::Sql => text.lines().zip(1..).filter(|(line, _)| line.contains("--")).map(|(_, at)| at).collect(),
            Self::Hash => at_line_start(text.strip_prefix("#!").unwrap_or(text), &["#"]),
            Self::Toml => in_toml(text),
            Self::Inno => at_line_start(text, &[";"]),
        }
    }
}

fn at_line_start(text: &str, marks: &[&str]) -> Vec<usize> {
    let starts = |line: &str| marks.iter().any(|mark| line.trim_start().starts_with(mark));
    let after_code = |line: &str| marks.iter().any(|mark| line.contains(&format!(" {mark} ")));
    text.lines().zip(1..).filter(|(line, _)| starts(line) || after_code(line)).map(|(_, at)| at).collect()
}

fn in_toml(text: &str) -> Vec<usize> {
    let commented = |line: &str| {
        let mut quote = None;
        line.chars().any(|c| {
            match quote {
                Some(open) if open == c => quote = None,
                None if matches!(c, '"' | '\'') => quote = Some(c),
                _ => {}
            }
            quote.is_none() && c == '#'
        })
    };
    text.lines().zip(1..).filter(|(line, _)| commented(line)).map(|(_, at)| at).collect()
}

fn in_rust(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = 0;
    let mut word = false;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let opened = if word { None } else { string_start(rest) };
        if rest.starts_with("//") {
            found.push(line_of(text, at));
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            found.push(line_of(text, at));
            at += block_length(rest);
        } else if let Some((start, hashes)) = opened {
            at += start + string_length(&rest[start..], hashes);
        } else if c == '\'' {
            at += char_length(rest);
        } else {
            at += c.len_utf8();
        }
        word = c.is_alphanumeric() || c == '_';
    }
    found
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

fn block_length(rest: &str) -> usize {
    let (mut depth, mut at) = (0, 0);
    while at < rest.len() {
        if rest[at..].starts_with("/*") {
            depth += 1;
            at += 2;
        } else if rest[at..].starts_with("*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return at;
            }
        } else {
            at += rest[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    rest.len()
}

fn string_start(rest: &str) -> Option<(usize, Option<usize>)> {
    if let Some(raw) = ["br", "cr", "r"].iter().find(|mark| rest.starts_with(**mark)) {
        let hashes = rest[raw.len()..].bytes().take_while(|b| *b == b'#').count();
        let start = raw.len() + hashes + 1;
        if rest.as_bytes().get(start - 1) == Some(&b'"') {
            return Some((start, Some(hashes)));
        }
    }
    ["\"", "b\"", "c\""].iter().find(|mark| rest.starts_with(**mark)).map(|mark| (mark.len(), None))
}

fn string_length(rest: &str, raw: Option<usize>) -> usize {
    if let Some(hashes) = raw {
        let end: String = iter::once('"').chain(iter::repeat_n('#', hashes)).collect();
        return rest.find(&end).map_or(rest.len(), |at| at + end.len());
    }
    let mut escaped = false;
    for (at, c) in rest.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return at + 1,
            _ => {}
        }
    }
    rest.len()
}

fn char_length(rest: &str) -> usize {
    let mut chars = rest.char_indices().skip(1);
    match chars.next() {
        Some((_, '\\')) => {
            chars.next();
            chars.find(|(_, c)| *c == '\'').map_or(rest.len(), |(at, _)| at + 1)
        }
        Some(_) => match chars.next() {
            Some((at, '\'')) => at + 1,
            _ => 1,
        },
        None => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_rust_comment_is_found() {
        for (code, lines) in [
            ("// a\nfn f() {}\n", vec![1]),
            ("/// a\n/// b\nfn f() {}\n", vec![1, 2]),
            ("//! a\n", vec![1]),
            ("let a = 1; // b\n", vec![1]),
            ("/* a /* b */ c */ let d = 1;\nlet e = 2; /* f */\n", vec![1, 2]),
            ("let a = '\"'; // b\n", vec![1]),
            ("let a = '\\''; // b\n", vec![1]),
            ("fn f<'a>(x: &'a str) {} // b\n", vec![1]),
            ("let a = r#\"\"// in\"#; // out\n", vec![1]),
            ("let a = \"\\\\\"; // b\n", vec![1]),
            ("let a = \"é\nb\";\n// c", vec![3]),
        ] {
            assert_eq!(in_rust(code), lines, "{code}");
        }
    }

    #[test]
    fn what_only_looks_like_a_rust_comment_is_let_through() {
        for code in [
            "let a = \"https://x.org\";",
            "let a = \"\\\"// b\";",
            "let a = r\"c:\\\"; let b = \"//\";",
            "let a = br##\"// \"# /* \"##;",
            "let a = b\"//\"; let b = c\"/*\";",
            "let a = ['/', '/']; let b = '\\u{2f}';",
            "'outer: loop { break 'outer; }",
            "let r#type = 1 / 2;",
        ] {
            assert!(in_rust(code).is_empty(), "{code}");
        }
    }

    #[test]
    fn the_other_languages_have_their_own_marks() {
        let found = |name: &str, text: &str| Language::of(name).unwrap().comments(text);
        assert_eq!(found("a/b.sql", "-- a\nCREATE x; -- b\nSELECT 1;\n"), [1, 2]);
        assert_eq!(found("run.sh", "#!/bin/sh\n# a\necho \"$#\"\nls # b\n"), [2, 4]);
        assert_eq!(found("Makefile", "a:\n\techo b\n# c\n"), [3]);
        assert_eq!(found("ci.yml", "on: push\n  # a\n"), [2]);
        assert_eq!(found("Cargo.toml", "a = \"#b\"\nc = 1 # d\n"), [2]);
        assert_eq!(found("bridge.js", "var a = \"http://b\";\n  // c\n"), [2]);
        assert_eq!(found("stacks.iss", "; a\nName: \"b\"; Flags: c\n"), [1]);
        assert_eq!(Language::of("README.md"), None);
    }
}
