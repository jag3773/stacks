//! Which files a device syncs: one list of lines, where the last one that matches a file decides.
//!
//! A line alone leaves out, `!` brings back, `#` starts a comment. A line is a pattern as in `.gitignore` (`*.tmp`,
//! `/Top only`, `Archive/`, `a/**/b`), or one of `type:pdf`, `ext:mp4`, `larger:50MB`. Unlike git, a file comes back
//! even if its folder is left out, and `a` and `A` are one letter: on many disks `.GIT` is `.git`.
//! No path is special in the code: the defaults are lines like any other.

use std::{fmt, path::Path};

use regex::{RegexSet, RegexSetBuilder};
use unicode_normalization::UnicodeNormalization;

use crate::{
    files::is_image,
    lang::{colon, quoted, tr},
    path::VaultPath,
};

mod pattern;
#[cfg(test)]
mod tests;

/// What is left out unless the user says otherwise. `.git` without a slash: in a worktree or a submodule it is a file.
const DEFAULTS: [&str; 11] = [
    ".git",
    ".trash/",
    ".obsidian/",
    ".stacks-*.tmp",
    "*.tmp",
    "~$*",
    ".~lock.*",
    "*.swp",
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
];

/// Sound and video, by extension.
const MEDIA: [&str; 25] = [
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "mpg", "mpeg", "wmv", "flv", "3gp", "ogv", "mp3", "m4a", "m4b", "wav",
    "ogg", "oga", "opus", "flac", "aac", "aif", "aiff", "wma", "mka",
];

/// Memory the compiled patterns may take. Thousands of lines fit.
const MOST_MEMORY: usize = 256 << 20;

/// The list, ready to judge files.
#[derive(Clone, Debug)]
pub struct Rules {
    lines: Vec<String>,
    rules: Vec<Rule>,
    /// For each rule, the paths its pattern matches. A rule that is not a pattern matches none here.
    hits: RegexSet,
    /// For each rule, the folders that may hold a file it matches. A rule that is not a pattern may match in any.
    reach: RegexSet,
}

#[derive(Clone, Debug)]
struct Rule {
    /// Its place in `Rules::lines`.
    line: usize,
    /// It starts with `!`.
    back: bool,
    what: What,
}

#[derive(Clone, Debug)]
enum What {
    /// `whole`: where it matches one possible entry of a folder by its place alone, it matches all of them.
    Path {
        whole: bool,
    },
    Kind(Kind),
    /// In lowercase, without its dot.
    Extension(String),
    Larger(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Note,
    Pdf,
    Image,
    Media,
    Other,
}

/// What the rules say of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict<'a> {
    Synced,
    /// The line that left it out.
    LeftOut(&'a str),
}

/// A line that says nothing that can be followed. It is refused, never skipped: files would leave against a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadRule {
    pub line: String,
    pub why: &'static str,
}

impl fmt::Display for BadRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&colon(quoted(&self.line), self.why))
    }
}

impl std::error::Error for BadRule {}

/// The same lines are the same rules.
impl PartialEq for Rules {
    fn eq(&self, other: &Rules) -> bool {
        self.lines == other.lines
    }
}

impl Rules {
    pub fn parse(lines: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Rules, BadRule> {
        let lines: Vec<String> = lines.into_iter().map(|line| line.as_ref().to_string()).collect();
        let (mut rules, mut hits, mut reach) = (Vec::new(), Vec::new(), Vec::new());
        for (line, text) in lines.iter().enumerate() {
            let read = read(text).map_err(|why| BadRule { line: text.clone(), why })?;
            if let Some(read) = read {
                rules.push(Rule { line, back: read.back, what: read.what });
                hits.push(read.hits);
                reach.push(read.reach);
            }
        }
        // Each line was checked: only their sum can be too much.
        let set = |all: &[String]| {
            RegexSetBuilder::new(all).case_insensitive(true).size_limit(MOST_MEMORY).build().map_err(|_| BadRule {
                line: lines.last().cloned().unwrap_or_default(),
                why: tr("there are too many rules", "il y a trop de règles"),
            })
        };
        let (hits, reach) = (set(&hits)?, set(&reach)?);
        Ok(Rules { lines, rules, hits, reach })
    }

    /// The line that leaves out what `pattern` says, whatever it starts with: a file may be called `#1.md`.
    pub fn leaving_out(pattern: &str) -> String {
        let escape = if pattern.starts_with(['#', '!']) { "\\" } else { "" };
        format!("{escape}{pattern}")
    }

    /// The lines of a new list, for its user to change.
    pub fn defaults() -> Vec<String> {
        DEFAULTS.map(String::from).to_vec()
    }

    /// The lines as they were given, comments included.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn judge(&self, path: &VaultPath, size: u64) -> Verdict<'_> {
        let hits = self.hits.matches(path.as_str());
        let last = self.rules.iter().enumerate().rev().find(|(i, rule)| match &rule.what {
            What::Path { .. } => hits.matched(*i),
            What::Kind(kind) => *kind == kind_of(path),
            What::Extension(extension) => *extension == path.extension(),
            What::Larger(most) => size > *most,
        });
        match last {
            Some((_, rule)) if !rule.back => Verdict::LeftOut(&self.lines[rule.line]),
            _ => Verdict::Synced,
        }
    }

    /// The folder can be skipped whole: a rule leaves out everything in it, and no later rule may bring a part back.
    /// In doubt it is false, and its files are judged one by one.
    pub fn prunes(&self, folder: &VaultPath) -> bool {
        let own = self.hits.matches(folder.as_str());
        let entry = if folder.is_root() { "x".to_string() } else { format!("{folder}/x") };
        let entry = self.hits.matches(&entry);
        let reach = self.reach.matches(folder.as_str());
        for (i, rule) in self.rules.iter().enumerate().rev() {
            if rule.back && reach.matched(i) {
                return false;
            }
            let covers = own.matched(i) || matches!(rule.what, What::Path { whole: true }) && entry.matched(i);
            if !rule.back && covers {
                return true;
            }
        }
        false
    }
}

/// One line, read.
struct Read {
    back: bool,
    what: What,
    hits: String,
    reach: String,
}

/// `None` for a blank line or a comment.
fn read(line: &str) -> Result<Option<Read>, &'static str> {
    let text = trim(line);
    if text.is_empty() || text.starts_with('#') {
        return Ok(None);
    }
    if text.chars().any(char::is_control) {
        return Err(tr("a name cannot hold this character", "un nom ne peut pas contenir ce caractère"));
    }
    let (back, text) = match text.strip_prefix('!') {
        Some(rest) => (true, trim(rest)),
        None => (false, text),
    };
    let what = match text.split_once(':') {
        Some((word, value)) if word.eq_ignore_ascii_case("type") => What::Kind(kind_named(value.trim())?),
        Some((word, value)) if word.eq_ignore_ascii_case("ext") => What::Extension(extension(value.trim())?),
        Some((word, value)) if word.eq_ignore_ascii_case("larger") => What::Larger(size(value.trim())?),
        _ => {
            // Paths are in this form too: an accent typed apart from its letter is the same name.
            let pattern = pattern::read(&text.nfc().collect::<String>())?;
            let what = What::Path { whole: pattern.whole };
            return Ok(Some(Read { back, what, hits: pattern.hits, reach: pattern.reach }));
        }
    };
    Ok(Some(Read { back, what, hits: pattern::NOTHING.into(), reach: String::new() }))
}

/// Without the spaces around it, unless `\` keeps the last one, as in git.
fn trim(text: &str) -> &str {
    let text = text.trim_start();
    let end = text.trim_end();
    let escapes = end.len() - end.trim_end_matches('\\').len();
    if escapes % 2 == 1 && text[end.len()..].starts_with(' ') { &text[..end.len() + 1] } else { end }
}

fn kind_named(word: &str) -> Result<Kind, &'static str> {
    let known = [
        ("note", Kind::Note),
        ("pdf", Kind::Pdf),
        ("image", Kind::Image),
        ("media", Kind::Media),
        ("other", Kind::Other),
    ];
    known
        .iter()
        .find(|(name, _)| word.eq_ignore_ascii_case(name))
        .map(|(_, kind)| *kind)
        .ok_or(tr("the types are note, pdf, image, media and other", "les types sont note, pdf, image, media et other"))
}

fn kind_of(path: &VaultPath) -> Kind {
    let extension = path.extension();
    match extension.as_str() {
        "md" => Kind::Note,
        "pdf" => Kind::Pdf,
        // The pictures of a phone: the app does not show them, and they are pictures all the same.
        "heic" | "heif" => Kind::Image,
        _ if is_image(Path::new(path.name())) => Kind::Image,
        e if MEDIA.contains(&e) => Kind::Media,
        _ => Kind::Other,
    }
}

fn extension(text: &str) -> Result<String, &'static str> {
    let text = text.strip_prefix('.').unwrap_or(text);
    if text.is_empty() || text.contains(['.', '/', '\\', ',', ';', '*', '?', ' ']) {
        return Err(tr("write one extension, like ext:mp4", "écrivez une extension, comme ext:mp4"));
    }
    Ok(text.to_lowercase().nfc().collect())
}

/// `50MB`, `1.5 GB`: thousands of bytes, as the system's file manager and the bucket's bill count them.
fn size(text: &str) -> Result<u64, &'static str> {
    let wrong = tr("write a size, like larger:50MB", "écrivez une taille, comme larger:50MB");
    let digits = text.find(|c: char| !c.is_ascii_digit() && c != '.').ok_or(wrong)?;
    let (number, unit) = text.split_at(digits);
    let unit = match unit.trim().to_ascii_uppercase().as_str() {
        "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => return Err(wrong),
    };
    let number: f64 = number.parse().map_err(|_| wrong)?;
    Ok((number * unit).round() as u64)
}
