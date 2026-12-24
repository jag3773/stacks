//! The sources found for what is typed in the picker.

use std::cmp::Reverse;

use logic::{front::PropertyValue, path::VaultPath};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::{
    citation::{plain, property},
    js::{is_space, re},
    names::{display_name, family_of, names_from_property},
    properties::{PropertyKey, PropertyNames},
};

/// A source as the picker shows and searches it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CiteRef {
    pub key: String,
    pub title: String,
    /// Family names, or an organization's name, joined with ", ".
    pub authors: String,
    /// Full names, joined with ", ", so that a given name finds its author too.
    pub creators: String,
    pub year: String,
    pub path: VaultPath,
}

/// What the picker shows of a note; `None` without a citekey. Editors stand in for missing authors.
pub fn cite_ref(properties: &[(String, PropertyValue)], names: &PropertyNames, path: &VaultPath) -> Option<CiteRef> {
    let raw = |key| property(properties, names.get(key));
    let get = |key| raw(key).map(plain).unwrap_or_default();
    let people = |key| raw(key).map(names_from_property).filter(|list| !list.is_empty());
    let creators = people(PropertyKey::Authors).or_else(|| people(PropertyKey::Editors)).unwrap_or_default();
    let listed =
        |of: fn(&_) -> String| creators.iter().map(of).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ");
    let published = get(PropertyKey::Published);
    let year = Some(get(PropertyKey::Year))
        .filter(|year| !year.is_empty())
        .or_else(|| re!(r"^\d{4}").find(&published).map(|year| year.as_str().to_string()));
    Some(CiteRef {
        key: Some(get(PropertyKey::Citekey)).filter(|key| !key.is_empty())?,
        title: get(PropertyKey::Title),
        authors: listed(family_of),
        creators: listed(display_name),
        year: year.unwrap_or_default(),
        path: path.clone(),
    })
}

/// Lowercase, without accents, so that "garcia" finds "García".
fn fold(s: &str) -> String {
    s.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
}

/// `word` starts a word of `text`: what comes before it does not belong to a word.
fn starts_a_word(text: &str, word: &str, in_word: fn(char) -> bool) -> bool {
    text.match_indices(word).any(|(at, _)| !text[..at].ends_with(in_word))
}

/// How well a source answers a query, `None` when a word of the query is nowhere in it. The start of the
/// citekey counts most, then the year and the authors, then the title.
pub fn score_ref(source: &CiteRef, query: &str) -> Option<u32> {
    let key = fold(&source.key);
    let authors = fold(&format!("{}; {}", source.authors, source.creators));
    let title = fold(&source.title);
    let year = source.year.as_str();
    let score = |word: &str| {
        Some(match word {
            w if key.starts_with(w) => 8,
            w if year == w => 6,
            w if starts_a_word(&authors, w, char::is_alphabetic) => 5,
            w if starts_a_word(&title, w, char::is_alphanumeric) => 3,
            w if key.contains(w) => 2,
            w if authors.contains(w) || title.contains(w) || year.contains(w) => 1,
            _ => return None,
        })
    };
    fold(query).split(is_space).filter(|word| !word.is_empty()).map(score).sum()
}

/// The sources that answer a query, the best first; among equals the newest, then by citekey.
pub fn search_refs<'a>(refs: &'a [CiteRef], query: &str, limit: usize) -> Vec<&'a CiteRef> {
    let mut found: Vec<(u32, &CiteRef)> = refs.iter().filter_map(|r| Some((score_ref(r, query)?, r))).collect();
    found.sort_by_cached_key(|(score, r)| {
        (Reverse(*score), Reverse(r.year.clone()), fold(&r.key), Reverse(r.key.clone()))
    });
    found.into_iter().take(limit).map(|(_, r)| r).collect()
}
