//! Which note each record belongs to. A record has one note at most, and a note one record; the strongest
//! signal decides first, over all the records, so that importing a file again finds the same notes.

use std::collections::{HashMap, HashSet};

use logic::front::PropertyValue;
use unicode_normalization::UnicodeNormalization;

use super::{
    MatchedBy, Naming,
    note::{VaultNote, zotero_items},
};
use crate::{
    identifiers::{canonical_isbn, normalize_doi},
    importers::Record,
    js::{collapse_space, trim},
    metadata::types::{ReferenceData, year_from},
    names::{family_of, name_from_value},
    properties::PropertyKey,
    settings::Settings,
    text::as_text,
    traits::LibraryError,
};

/// A text to compare with others: without case, nor the way its accents are encoded, which changes from one
/// disk to another.
pub(super) fn low(s: &str) -> String {
    trim(s).to_lowercase().nfc().collect()
}

fn title_key(title: &str) -> String {
    collapse_space(&low(title))
}

/// A note with what records are compared to.
pub(super) struct Candidate<'a> {
    pub note: &'a VaultNote,
    /// Its file name and its citekey property.
    pub name: String,
    pub citekey: Option<String>,
    zotero: Vec<String>,
    identifiers: Vec<String>,
    title: Option<String>,
    year: Option<i32>,
    /// The family name of its first creator.
    family: Option<String>,
}

impl<'a> Candidate<'a> {
    pub fn new(note: &'a VaultNote, settings: &Settings) -> Candidate<'a> {
        let value = |key: PropertyKey| note.property(settings.prop(key));
        let text = |key: PropertyKey| match value(key)? {
            v @ (PropertyValue::Text(_) | PropertyValue::Number(_)) => {
                Some(trim(&as_text(v)).to_string()).filter(|s| !s.is_empty())
            }
            _ => None,
        };
        let mut zotero = zotero_items(&text(PropertyKey::Zotero).unwrap_or_default());
        zotero.extend(note.zotero_items.iter().cloned());
        let first_creator = |key: PropertyKey| {
            let names = value(key)?.items();
            names.iter().map(|name| family_of(&name_from_value(name))).find(|family| !family.is_empty())
        };
        Candidate {
            note,
            name: low(note.path.stem()),
            citekey: text(PropertyKey::Citekey).map(|key| low(&key)),
            zotero,
            identifiers: identifiers(text(PropertyKey::Doi).as_deref(), text(PropertyKey::Isbn).as_deref()),
            title: text(PropertyKey::Title).or_else(|| note.heading.clone()).map(|title| title_key(&title)),
            year: year_from(&text(PropertyKey::Year).or_else(|| text(PropertyKey::Published)).unwrap_or_default()),
            family: first_creator(PropertyKey::Authors)
                .or_else(|| first_creator(PropertyKey::Editors))
                .map(|family| low(&family)),
        }
    }

    /// Every Zotero item it links to is in a group library.
    pub fn is_group(&self) -> bool {
        !self.zotero.is_empty() && !self.zotero.iter().any(|item| item.starts_with("library/"))
    }

    /// The item of the user's own library it links to.
    pub fn personal_item(&self) -> Option<&str> {
        self.zotero.iter().map(String::as_str).find(|item| item.starts_with("library/"))
    }

    /// Whether a source with the title of this note is the same work: not when its year or its first
    /// creator differs, yes when both agree, and unknown (`None`) without one of them.
    pub fn same_work(&self, data: &ReferenceData) -> Option<bool> {
        let family = data.family_names.first().filter(|family| !family.is_empty()).map(|family| low(family));
        let same_year = self.year.zip(data.year).map(|(a, b)| a == b);
        let same_family = self.family.as_ref().zip(family.as_ref()).map(|(a, b)| a == b);
        if same_year == Some(false) || same_family == Some(false) { Some(false) } else { same_year.and(same_family) }
    }
}

/// A DOI and an ISBN in the forms they are compared by.
fn identifiers(doi: Option<&str>, isbn: Option<&str>) -> Vec<String> {
    let doi = doi.and_then(normalize_doi).map(|doi| format!("doi:{}", doi.to_lowercase()));
    let isbn = isbn.and_then(canonical_isbn).map(|isbn| format!("isbn:{isbn}"));
    doi.into_iter().chain(isbn).collect()
}

/// The Zotero item of a record with its library, as the links write it. An item of a group never matches a
/// personal one with the same key.
pub(super) fn zotero_id(r: &Record) -> Option<String> {
    let library = r.zotero_library.as_deref().unwrap_or("library");
    r.zotero_key.as_ref().map(|key| format!("{library}/{key}"))
}

/// The note of each record, and the reverse.
pub(super) struct Matches {
    pub of_record: Vec<Option<(usize, MatchedBy)>>,
    pub of_note: Vec<Option<usize>>,
}

impl Matches {
    fn is_free(&self, note: usize) -> bool {
        self.of_note[note].is_none()
    }

    fn claim(&mut self, record: usize, note: Option<usize>, by: MatchedBy) {
        let Some(note) = note.filter(|note| self.is_free(*note)) else { return };
        if self.of_record[record].is_none() {
            self.of_record[record] = Some((note, by));
            self.of_note[note] = Some(record);
        }
    }
}

/// The notes, found by each thing that tells one.
pub(super) struct Catalog<'a> {
    pub notes: &'a [Candidate<'a>],
    by_name: HashMap<&'a str, usize>,
    by_citekey: HashMap<&'a str, usize>,
    by_zotero: HashMap<&'a str, Vec<usize>>,
    by_identifier: HashMap<&'a str, Vec<usize>>,
    by_title: HashMap<&'a str, Vec<usize>>,
}

impl<'a> Catalog<'a> {
    pub fn new(notes: &'a [Candidate<'a>]) -> Catalog<'a> {
        let mut by_citekey = HashMap::new();
        let mut by_zotero: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut by_identifier: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut by_title: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, note) in notes.iter().enumerate() {
            if let Some(citekey) = &note.citekey {
                by_citekey.entry(citekey.as_str()).or_insert(i);
            }
            for item in note.zotero.iter().collect::<HashSet<_>>() {
                by_zotero.entry(item).or_default().push(i);
            }
            for id in &note.identifiers {
                by_identifier.entry(id).or_default().push(i);
            }
            if let Some(title) = &note.title {
                by_title.entry(title).or_default().push(i);
            }
        }
        let by_name = notes.iter().enumerate().map(|(i, note)| (note.name.as_str(), i)).collect();
        Catalog { notes, by_name, by_citekey, by_zotero, by_identifier, by_title }
    }

    /// The notes with a title.
    pub fn titled(&self, title: &str) -> &[usize] {
        if title.is_empty() { &[] } else { self.by_title.get(title_key(title).as_str()).map_or(&[], Vec::as_slice) }
    }

    pub fn matches(&self, records: &[Record], naming: &Naming) -> Result<Matches, LibraryError> {
        let mut m = Matches { of_record: vec![None; records.len()], of_note: vec![None; self.notes.len()] };
        let keys: Vec<Option<String>> = records.iter().map(|r| r.citekey.as_deref().map(low)).collect();
        for (map, by) in [(&self.by_name, MatchedBy::FileName), (&self.by_citekey, MatchedBy::Citekey)] {
            for (i, key) in keys.iter().enumerate() {
                m.claim(i, key.as_deref().and_then(|key| map.get(key)).copied(), by);
            }
        }
        for (i, r) in records.iter().enumerate() {
            let notes = zotero_id(r).and_then(|id| self.by_zotero.get(id.as_str()));
            let free = notes.and_then(|notes| notes.iter().copied().find(|note| m.is_free(*note)));
            m.claim(i, free, MatchedBy::ZoteroLink);
        }
        // The note named by the record's own key is another's already: nothing weaker may give it one.
        let named = |i: usize| keys[i].as_deref().is_some_and(|key| self.by_name.contains_key(key));
        self.match_identifiers(records, &named, &mut m);
        self.match_keyless(records, naming, &mut m)?;
        self.match_titles(records, &named, &mut m);
        Ok(m)
    }

    /// By a DOI or an ISBN that one record and one note have.
    fn match_identifiers(&self, records: &[Record], named: &dyn Fn(usize) -> bool, m: &mut Matches) {
        let of: Vec<Vec<String>> =
            records.iter().map(|r| identifiers(r.data.doi.as_deref(), r.data.isbn.as_deref())).collect();
        let mut count: HashMap<&str, usize> = HashMap::new();
        for id in of.iter().flatten() {
            *count.entry(id).or_default() += 1;
        }
        for (i, ids) in of.iter().enumerate().filter(|(i, _)| !named(*i)) {
            for id in ids.iter().filter(|id| count.get(id.as_str()) == Some(&1)) {
                if let Some([note]) = self.by_identifier.get(id.as_str()).map(Vec::as_slice) {
                    m.claim(i, Some(*note), MatchedBy::Identifier);
                }
            }
        }
    }

    /// A record without any key: the note an earlier import made for it has its title, and the key the
    /// pattern makes for it (perhaps with a letter or two added), or its year and first creator.
    fn match_keyless(&self, records: &[Record], naming: &Naming, m: &mut Matches) -> Result<(), LibraryError> {
        for (i, r) in records.iter().enumerate() {
            let titled = self.titled(&r.data.title);
            if r.citekey.is_some() || r.zotero_key.is_some() || titled.is_empty() {
                continue;
            }
            let made = low(&naming.citekey(r)?);
            let is_made = |key: &str| {
                let added = key.strip_prefix(made.as_str());
                added.is_some_and(|added| added.len() <= 2 && added.bytes().all(|b| b.is_ascii_lowercase()))
            };
            let free: Vec<usize> = titled.iter().copied().filter(|note| m.is_free(*note)).collect();
            let named = |note: &&usize| is_made(&self.notes[**note].name);
            let keyed = |note: &&usize| self.notes[**note].citekey.as_deref().is_some_and(is_made);
            if let Some(note) = only(free.iter().filter(|note| named(note) || keyed(note))) {
                m.claim(i, Some(*note), if named(&note) { MatchedBy::FileName } else { MatchedBy::Citekey });
                continue;
            }
            let same = free.iter().filter(|note| self.notes[**note].same_work(&r.data) == Some(true));
            m.claim(i, only(same).copied(), MatchedBy::Title);
        }
        Ok(())
    }

    /// By a title that one record and one note have, unless they are two works with the same title.
    fn match_titles(&self, records: &[Record], named: &dyn Fn(usize) -> bool, m: &mut Matches) {
        let titles: Vec<String> = records.iter().map(|r| title_key(&r.data.title)).collect();
        let mut count: HashMap<&str, usize> = HashMap::new();
        for title in &titles {
            *count.entry(title).or_default() += 1;
        }
        for (i, r) in records.iter().enumerate() {
            if count.get(titles[i].as_str()) != Some(&1) || named(i) {
                continue;
            }
            let notes = self.titled(&r.data.title).iter();
            let same = notes.filter(|n| m.is_free(**n) && self.notes[**n].same_work(&r.data) != Some(false));
            let note = only(same).copied();
            m.claim(i, note, MatchedBy::Title);
        }
    }
}

/// The item of an iterator that has one and no more.
fn only<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    items.next().filter(|_| items.next().is_none())
}
