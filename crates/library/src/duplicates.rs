//! Finding the same source filed twice, and what merging one note into another changes. Nothing here is a
//! guess: two notes match only on the same DOI, ISBN or URL, or the same title and year.

mod body;
mod choice;
mod properties;

use std::collections::{BTreeMap, HashMap};

use logic::{front::PropertyValue, lang::tr, path::VaultPath};
use unicode_normalization::UnicodeNormalization;

pub(crate) use body::gap_after;
pub use body::{BodyMerge, merge_body, paragraphs, split_note};
pub use choice::{MergeChoice, Ticket};
pub use properties::{ChangeKind, MergeOptions, PropertyChange, PropertyConflict, conflicts, merge_properties};

use crate::{
    identifiers::{canonical_isbn, normalize_doi},
    js::{re, trim},
    library::Properties,
    properties::{PropertyKey, PropertyNames},
    text::as_text,
};

#[derive(Clone, Debug)]
pub struct DupNote {
    pub path: VaultPath,
    pub properties: Properties,
}

pub struct DupOptions<'a> {
    pub names: &'a PropertyNames,
    /// Other properties a URL is read from, such as the `source` of a clip.
    pub url_properties: &'a [String],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchKind {
    Doi,
    Isbn,
    TitleYear,
    Url,
}

/// What two notes share, as it was compared.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MatchReason {
    pub kind: MatchKind,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicatePair {
    pub a: VaultPath,
    pub b: VaultPath,
    pub reasons: Vec<MatchReason>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateGroup {
    /// The notes, in path order.
    pub paths: Vec<VaultPath>,
    /// Every two of them that match, and why.
    pub pairs: Vec<DuplicatePair>,
}

/// The first value of a property, as text.
pub(crate) fn first(v: &PropertyValue) -> String {
    match v {
        PropertyValue::List(items) => trim(items.first().map_or("", |s| s)).to_string(),
        one => trim(&as_text(one)).to_string(),
    }
}

/// A title as titles are compared: without accents, case and punctuation.
pub fn normalize_title(title: &str) -> String {
    let plain: String = title.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    let words = plain.to_lowercase();
    re!(r"[^\p{L}\p{N}]+").replace_all(&words, " ").trim().to_string()
}

/// A URL as URLs are compared: its scheme and host in lower case, without the usual port or a final slash.
pub fn normalize_url(raw: &str) -> Option<String> {
    let s = trim(raw);
    if !re!("(?i)^https?://").is_match(s) {
        return None;
    }
    let Ok(url) = url::Url::parse(s) else { return Some(s.trim_end_matches('/').to_string()) };
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let part = |mark: &str, part: Option<&str>| match part {
        Some(part) if !part.is_empty() => format!("{mark}{part}"),
        _ => String::new(),
    };
    let (host, path) = (url.host_str().unwrap_or_default(), url.path().trim_end_matches('/'));
    let (query, fragment) = (part("?", url.query()), part("#", url.fragment()));
    Some(format!("{}://{host}{port}{path}{query}{fragment}", url.scheme()))
}

/// What a note is matched on.
pub fn match_keys(p: &Properties, o: &DupOptions) -> Vec<MatchReason> {
    let field = |key| p.get(o.names.get(key));
    let mut out = Vec::new();
    let mut put = |kind, value: Option<String>| {
        let new = value.map(|value| MatchReason { kind, value }).filter(|r| !out.contains(r));
        out.extend(new);
    };
    put(MatchKind::Doi, normalize_doi(&first(field(PropertyKey::Doi))).map(|doi| doi.to_lowercase()));
    put(MatchKind::Isbn, canonical_isbn(&first(field(PropertyKey::Isbn))));
    for name in std::iter::once(o.names.get(PropertyKey::Url)).chain(o.url_properties.iter().map(|n| &**n)) {
        match p.get(name) {
            PropertyValue::List(urls) => urls.iter().for_each(|url| put(MatchKind::Url, normalize_url(url))),
            one => put(MatchKind::Url, normalize_url(&as_text(one))),
        }
    }
    let title = normalize_title(&first(field(PropertyKey::Title)));
    let years = [PropertyKey::Year, PropertyKey::Published].map(|key| first(field(key)));
    let written = years.iter().find(|y| !y.is_empty());
    let year = written.and_then(|y| re!(r"\d{4}").find(y)).filter(|_| !title.is_empty());
    put(MatchKind::TitleYear, year.map(|y| format!("{title} ({})", y.as_str())));
    out
}

/// Why two notes match, in the words of the report, which the plugin writes too.
pub fn describe_reason(r: &MatchReason) -> String {
    let what = match r.kind {
        MatchKind::Doi => "same DOI",
        MatchKind::Isbn => "same ISBN",
        MatchKind::Url => "same URL",
        MatchKind::TitleYear => "same title and year:",
    };
    format!("{what} {}", r.value)
}

/// `describe_reason` in the language of the interface.
pub fn shown_reason(r: &MatchReason) -> String {
    let what = match r.kind {
        MatchKind::Doi => tr("same DOI", "même DOI"),
        MatchKind::Isbn => tr("same ISBN", "même ISBN"),
        MatchKind::Url => tr("same URL", "même URL"),
        MatchKind::TitleYear => tr("same title and year:", "mêmes titre et année :"),
    };
    format!("{what} {}", r.value)
}

/// The note that stands for the group of `i`.
fn root(parent: &[usize], mut i: usize) -> usize {
    while parent[i] != i {
        i = parent[i];
    }
    i
}

/// The notes that share a DOI, an ISBN, a URL, or a title and year, always in the same order.
pub fn find_duplicates(notes: &[DupNote], o: &DupOptions) -> Vec<DuplicateGroup> {
    let mut notes: Vec<&DupNote> = notes.iter().collect();
    notes.sort_by(|a, b| a.path.cmp(&b.path));
    let mut by_key: HashMap<MatchReason, Vec<usize>> = HashMap::new();
    for (i, note) in notes.iter().enumerate() {
        for key in match_keys(&note.properties, o) {
            by_key.entry(key).or_default().push(i);
        }
    }
    let mut pairs: BTreeMap<(usize, usize), Vec<MatchReason>> = BTreeMap::new();
    let mut parent: Vec<usize> = (0..notes.len()).collect();
    for (reason, same) in &by_key {
        for (n, &a) in same.iter().enumerate() {
            for &b in &same[n + 1..] {
                pairs.entry((a, b)).or_default().push(reason.clone());
                // The first note in path order stands for the group.
                let (ra, rb) = (root(&parent, a), root(&parent, b));
                parent[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut groups: BTreeMap<usize, DuplicateGroup> = BTreeMap::new();
    for ((a, b), mut reasons) in pairs {
        reasons.sort();
        let group =
            groups.entry(root(&parent, a)).or_insert_with(|| DuplicateGroup { paths: Vec::new(), pairs: Vec::new() });
        let (a, b) = (notes[a].path.clone(), notes[b].path.clone());
        group.paths.extend([a.clone(), b.clone()]);
        group.pairs.push(DuplicatePair { a, b, reasons });
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    for group in &mut groups {
        group.paths.sort();
        group.paths.dedup();
    }
    groups
}

/// The note to keep unless the user says otherwise: the only one named after its own citekey. `None` when
/// none or several are.
pub fn preferred_keeper(notes: &[DupNote], citekey_property: &str) -> Option<VaultPath> {
    let mut named = notes.iter().filter(|n| {
        let key = first(n.properties.get(citekey_property));
        !key.is_empty() && key == n.path.stem()
    });
    let only = named.next()?;
    named.next().is_none().then(|| only.path.clone())
}
