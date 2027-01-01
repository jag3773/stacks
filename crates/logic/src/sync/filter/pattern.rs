//! A pattern of `.gitignore`, as regular expressions over the paths of a vault.
//!
//! `globset` is not used: it matches bytes, so that `?` is half of an `é` and `[é]` any letter that shares one of its
//! bytes.

use crate::lang::tr;

/// Matches no path.
pub(super) const NOTHING: &str = r"[^\x00-\x{10FFFF}]";

/// The longest pattern, in characters: a path has no more, and none this long fails to compile.
const LONGEST: usize = 1000;

/// The most folders in a pattern: each is a group inside the last one in `reach`.
const DEEPEST: usize = 50;

/// A pattern, translated.
#[derive(Debug)]
pub(super) struct Pattern {
    /// Matches a path that the pattern names, and every path inside a folder that it names.
    pub hits: String,
    /// Matches a folder that may hold such a path.
    pub reach: String,
    /// Its last part is any name, or it names only what is inside a folder: if `folder/x` matches, so does anything else
    /// in `folder`.
    pub whole: bool,
}

/// What a part of a pattern, between two `/`, stands for.
enum Part {
    /// `**`: any number of folders, or none.
    Folders,
    Name(String),
}

pub(super) fn read(text: &str) -> Result<Pattern, &'static str> {
    if text.chars().count() > LONGEST {
        return Err(tr("the pattern is too long", "le motif est trop long"));
    }
    let inside = text.ends_with('/');
    let body = text.trim_end_matches('/');
    // As in git: a slash at the start or in the middle ties the pattern to the top of the vault.
    let tied = body.contains('/');
    let body = body.strip_prefix('/').unwrap_or(body);
    let names: Vec<&str> = body.split('/').collect();
    if names.iter().any(|name| ["", ".", ".."].contains(name)) {
        return Err(tr("the pattern names no file", "le motif ne désigne aucun fichier"));
    }
    if names.len() > DEEPEST {
        return Err(tr("the pattern is too long", "le motif est trop long"));
    }
    let end = names.len() - 1;
    let parts = names.iter().enumerate().map(|(i, name)| match *name {
        // At the end, every name in the folder: what a name leaves out includes what is in it.
        "**" if i < end => Ok(Part::Folders),
        name => part(name).map(Part::Name),
    });
    let parts = parts.collect::<Result<Vec<_>, _>>()?;
    let any = names[end].chars().all(|c| c == '*');
    Ok(Pattern { hits: hits(&parts, tied, inside), reach: reach(&parts, tied), whole: inside || any })
}

fn hits(parts: &[Part], tied: bool, inside: bool) -> String {
    let mut out = String::from(if tied { "(?s)^" } else { "(?s)^(?:.*/)?" });
    for (i, part) in parts.iter().enumerate() {
        match part {
            Part::Folders => out.push_str("(?:.*/)?"),
            Part::Name(name) => {
                out.push_str(name);
                out.push_str(if i + 1 < parts.len() { "/" } else { "" });
            }
        }
    }
    out.push_str(if inside { "/" } else { "(?:/|$)" });
    out
}

/// The folders on the way to what the pattern names, and everything in it: `^(?:$|a(?:$|/b(?:$|/)))` for `/a/b`.
fn reach(parts: &[Part], tied: bool) -> String {
    let mut out = String::from("(?s)^");
    if !tied {
        return out;
    }
    let mut open = 0;
    for (i, part) in parts.iter().enumerate() {
        match part {
            // From here on, anywhere.
            Part::Folders => {
                out.push_str(if i == 0 { "" } else { "(?:$|/)" });
                out.push_str(&")".repeat(open));
                return out;
            }
            Part::Name(name) => {
                out.push_str(if i == 0 { "(?:$|" } else { "(?:$|/" });
                out.push_str(name);
                open += 1;
            }
        }
    }
    out.push_str("(?:$|/)");
    out.push_str(&")".repeat(open));
    out
}

/// One part, between two `/`: `*`, `?`, `[a-z]`, `[!a-z]`, and `\` before a character meant as itself.
fn part(text: &str) -> Result<String, &'static str> {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                while chars.next_if_eq(&'*').is_some() {}
                out.push_str("[^/]*");
            }
            '?' => out.push_str("[^/]"),
            '[' => out.push_str(&class(&mut chars)?),
            // git reads it as itself, other programs as a choice: neither is taken for the other.
            '{' => {
                return Err(tr(
                    "{a,b} is not understood: write one line for each, or \\{ for the character",
                    "{a,b} n'est pas compris : écrivez une ligne pour chacun, ou \\{ pour le caractère",
                ));
            }
            '\\' => push(&mut out, escaped(chars.next())?),
            c => push(&mut out, c),
        }
    }
    Ok(out)
}

fn push(out: &mut String, c: char) {
    out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4])));
}

/// The character after a `\`. Before a letter it was meant as the separator of Windows, and would match nothing.
fn escaped(c: Option<char>) -> Result<char, &'static str> {
    c.filter(|c| " \\#!*?[]{}-^:$~".contains(*c)).ok_or(tr(
        "\\ goes before a character like * or [: folders are separated by /",
        "\\ se place devant un caractère comme * ou [ : les dossiers sont séparés par /",
    ))
}

/// What follows a `[`, up to its `]`.
fn class(chars: &mut std::iter::Peekable<std::str::Chars>) -> Result<String, &'static str> {
    let wrong = tr(
        "the brackets are not right: write [abc], [a-z] or \\[ for the character",
        "les crochets sont incorrects : écrivez [abc], [a-z] ou \\[ pour le caractère",
    );
    let negated = chars.next_if(|c| ['!', '^'].contains(c)).is_some();
    let mut ranges = String::new();
    loop {
        let from = match chars.next().ok_or(wrong)? {
            ']' if !ranges.is_empty() => break,
            '[' if chars.peek() == Some(&':') => return Err(wrong),
            '\\' => escaped(chars.next())?,
            c => c,
        };
        push(&mut ranges, from);
        // A `-` before the closing bracket is itself.
        let mut ahead = chars.clone();
        if ahead.next() == Some('-') && ahead.peek().is_some_and(|c| *c != ']') {
            *chars = ahead;
            let to = match chars.next().ok_or(wrong)? {
                '\\' => escaped(chars.next())?,
                c => c,
            };
            if to < from {
                return Err(wrong);
            }
            ranges.push('-');
            push(&mut ranges, to);
        }
    }
    // Never a `/`, which a range like `.-0` holds.
    Ok(if negated { format!("[^/{ranges}]") } else { format!("[[{ranges}]&&[^/]]") })
}
