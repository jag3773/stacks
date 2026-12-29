//! Citations written into notes: the sources found for the picker, the text inserted (`[[key]]`,
//! `[@key]` or both), a key added to the citation at the cursor, and the sources a draft cites.

mod search;

pub use search::{CiteRef, cite_ref, score_ref, search_refs};

use crate::{
    js::{re, trim},
    settings::CiteFormat,
};

/// A source in a citation being inserted. `link` is what reaches its note from the draft, the citekey
/// when it is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CiteChoice {
    pub key: String,
    pub link: Option<String>,
    pub locator: Option<String>,
}

/// A locator as Pandoc reads it: a bare number is a page ("12" is "p. 12").
pub fn pandoc_locator(raw: &str) -> String {
    let s = trim(raw);
    match re!(r"^\d[\d\s,–-]*$").is_match(s) {
        true => format!("{} {s}", if s.contains(['-', '–', ',']) { "pp." } else { "p." }),
        false => s.to_string(),
    }
}

/// `@key`, or `@{key}` when it has characters Pandoc would stop at.
pub fn pandoc_key(key: &str) -> String {
    if re!(r"^[\p{L}\p{N}_](?:[\p{L}\p{N}_:.#$%&\-+?<>~/]*[\p{L}\p{N}_])?$").is_match(key) {
        format!("@{key}")
    } else {
        format!("@{{{key}}}")
    }
}

fn locator_of(choice: &CiteChoice) -> Option<String> {
    choice.locator.as_deref().map(pandoc_locator).filter(|l| !l.is_empty())
}

/// One source inside Pandoc's brackets: `@key, p. 12`.
fn pandoc_cite(choice: &CiteChoice) -> String {
    let key = pandoc_key(&choice.key);
    locator_of(choice).map_or(key.clone(), |locator| format!("{key}, {locator}"))
}

/// `[[link|key]]`, or `[[key]]` when the citekey reaches the note.
fn wikilink(choice: &CiteChoice) -> String {
    match &choice.link {
        Some(link) if *link != choice.key => format!("[[{link}|{}]]", choice.key),
        _ => format!("[[{}]]", choice.key),
    }
}

fn joined(choices: &[CiteChoice], each: impl Fn(&CiteChoice) -> String, separator: &str) -> String {
    choices.iter().map(each).collect::<Vec<_>>().join(separator)
}

/// The text to insert for these sources.
pub fn format_cite(choices: &[CiteChoice], format: CiteFormat) -> String {
    if choices.is_empty() {
        return String::new();
    }
    let pandoc = || format!("[{}]", joined(choices, pandoc_cite, "; "));
    let located =
        |c: &CiteChoice| locator_of(c).map_or_else(|| wikilink(c), |locator| format!("{}, {locator}", wikilink(c)));
    match format {
        CiteFormat::Pandoc => pandoc(),
        CiteFormat::Wikilink => joined(choices, located, "; "),
        CiteFormat::Both => format!("{} {}", pandoc(), joined(choices, wikilink, " ")),
    }
}

/// The Pandoc citation (`[...@key...]`) around a place of a line: where its brackets are, in bytes.
pub fn pandoc_citation_at(line: &str, at: usize) -> Option<(usize, usize)> {
    re!(r"\[[^\[\]]*-?@[^\[\]]*\]")
        .find_iter(line)
        .map(|m| (m.start(), m.end() - 1))
        .find(|(open, close)| (open + 1..=*close).contains(&at))
}

/// What goes before the closing bracket to add sources to a Pandoc citation.
pub fn append_to_pandoc(choices: &[CiteChoice]) -> String {
    choices.iter().map(|c| format!("; {}", pandoc_cite(c))).collect()
}

/// The text with its code blanked out: nothing inside counts, and every place stays where it was.
fn mask_code(text: &str) -> String {
    re!(r"```[\s\S]*?```|`[^`\n]*`").replace_all(text, |m: &regex::Captures| " ".repeat(m[0].len())).into_owned()
}

/// The notes a draft links to or embeds (`[[target#heading|alias]]` is "target"), and where, in bytes.
pub fn wikilink_targets_in(text: &str) -> Vec<(String, usize)> {
    let masked = mask_code(text);
    let links = re!(r"\[\[([^\]|#^]+)(?:[#^][^\]|]*)?(?:\|[^\]]*)?\]\]").captures_iter(&masked);
    links
        .filter_map(|m| {
            // In a table, the bar of an alias is written `\|`.
            let target = trim(m[1].strip_suffix('\\').unwrap_or(&m[1]));
            (!target.is_empty()).then(|| (target.to_string(), m.get(0).map_or(0, |all| all.start())))
        })
        .collect()
}

/// The citekeys a draft cites as Pandoc does (`[@key]`, `@key`, `[-@key]`, `@{key}`), each once, and
/// where, in bytes. E-mail addresses and code are not citations.
pub fn pandoc_keys_in(text: &str) -> Vec<(String, usize)> {
    let masked = mask_code(text);
    let mut out: Vec<(String, usize)> = Vec::new();
    // The character before the @ is matched rather than looked behind at.
    let cites =
        re!(r"(^|[^\p{L}\p{N}_@.])-?@(?:\{([^}]+)\}|([\p{L}\p{N}_](?:[\p{L}\p{N}_:.#$%&\-+?<>~/]*[\p{L}\p{N}_])?))");
    for m in cites.captures_iter(&masked) {
        let key = trim(m.get(2).or_else(|| m.get(3)).map_or("", |key| key.as_str()));
        if !key.is_empty() && !out.iter().any(|(seen, _)| seen == key) {
            out.push((key.to_string(), m.get(1).map_or(0, |before| before.end())));
        }
    }
    out
}
