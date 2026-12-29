//! Which source a note is about, and which keys are taken.

use logic::{front::PropertyValue, path::VaultPath};

use super::{KeyInputs, Library, Properties};
use crate::{
    citekey::{CitekeyInput, disambiguate, generate_citekey},
    identifiers::{Identifier, IdentifierKind, canonical_isbn, normalize_doi, normalize_isbn},
    js::{re, trim},
    metadata::{pubmed::pubmed_url, types::ReferenceData},
    properties::PropertyKey,
    settings::Settings,
    text::as_text,
    traits::LibraryError,
};

/// How long the index may take to show a write.
const RESERVATION_MS: u64 = 10_000;

/// What a source is looked for by.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sought<'a> {
    pub doi: Option<&'a str>,
    pub isbn: Option<&'a str>,
    pub url: Option<&'a str>,
}

impl<'a> From<&'a ReferenceData> for Sought<'a> {
    fn from(data: &'a ReferenceData) -> Self {
        Sought { doi: data.doi.as_deref(), isbn: data.isbn.as_deref(), url: data.url.as_deref() }
    }
}

/// What makes two notes the same source: the DOI in lower case, the ISBN-13, or any URL without its final
/// slash. A note can have several: its own and the ones it was captured from.
#[derive(Clone, Debug, Default)]
pub(super) struct Identity {
    doi: Option<String>,
    isbn: Option<String>,
    urls: Vec<String>,
}

fn url_key(v: &str) -> Option<String> {
    let v = trim(v);
    re!("(?i)^https?://").is_match(v).then(|| v.strip_suffix('/').unwrap_or(v).to_string())
}

impl Identity {
    pub(super) fn new(sought: &Sought, more_urls: &[&str]) -> Identity {
        Identity {
            doi: sought.doi.and_then(normalize_doi).map(|doi| doi.to_lowercase()),
            isbn: sought.isbn.and_then(canonical_isbn),
            urls: sought.url.iter().chain(more_urls).filter_map(|u| url_key(u)).collect(),
        }
    }

    fn of_note(p: &Properties, settings: &Settings) -> Identity {
        let field = |key| as_text(p.get(settings.prop(key)));
        let (doi, isbn) = (field(PropertyKey::Doi), field(PropertyKey::Isbn));
        let names =
            std::iter::once(settings.prop(PropertyKey::Url)).chain(settings.url_properties.iter().map(|n| &**n));
        let urls: Vec<&str> = names
            .flat_map(|name| match p.get(name) {
                PropertyValue::Text(url) => std::slice::from_ref(url),
                PropertyValue::List(urls) => urls,
                _ => &[],
            })
            .map(String::as_str)
            .collect();
        Identity::new(&Sought { doi: Some(&doi), isbn: Some(&isbn), url: None }, &urls)
    }

    fn is_empty(&self) -> bool {
        self.doi.is_none() && self.isbn.is_none() && self.urls.is_empty()
    }

    fn same(&self, other: &Identity) -> bool {
        self.doi.is_some() && self.doi == other.doi
            || self.isbn.is_some() && self.isbn == other.isbn
            || self.urls.iter().any(|u| other.urls.contains(u))
    }
}

/// A key and an identity just written.
pub(super) struct Reservation {
    pub note: VaultPath,
    citekey: String,
    identity: Identity,
    until: u64,
}

/// The note is not `except`, which may be spelled in other letters than the disk's.
fn is_other(note: &VaultPath, except: Option<&VaultPath>) -> bool {
    except.is_none_or(|e| e != note && e.fold_key() != note.fold_key())
}

/// A key as keys are compared: whatever its case or accent encoding, since it names a file.
fn key_of(s: &str) -> String {
    VaultPath::new(trim(s)).map_or_else(|_| trim(s).to_lowercase(), |p| p.fold_key())
}

impl Library {
    pub(super) fn reserve(&self, note: &VaultPath, citekey: &str, identity: Identity) {
        let until = self.clock().now_ms() + RESERVATION_MS;
        let mut all = self.reservations();
        let now = self.clock().now_ms();
        all.retain(|r| r.until > now);
        all.push(Reservation { note: note.clone(), citekey: citekey.to_string(), identity, until });
    }

    /// The last reservation that `pick` picks something from. Those too old, or of a note that is gone, do
    /// not count.
    fn reserved<T>(&self, pick: impl Fn(&Reservation) -> Option<T>) -> Option<T> {
        let now = self.clock().now_ms();
        self.reservations().iter().rev().filter(|r| r.until > now && self.vault().exists(&r.note)).find_map(pick)
    }

    /// The note's citekey, even one the index does not show yet; empty when it has none.
    pub fn citekey_of(&self, note: &VaultPath) -> String {
        self.reserved(|r| (r.note == *note).then(|| r.citekey.clone()))
            .unwrap_or_else(|| trim(&as_text(self.properties(note).get(&self.prop(PropertyKey::Citekey)))).to_string())
    }

    /// The identifier a note has: its DOI, else its ISBN, else its URL.
    pub fn identifier_of(&self, note: &VaultPath) -> Option<Identifier> {
        self.identifier_in(&self.properties(note))
    }

    /// The note that has this identifier, before any request: it answers offline too.
    pub fn find_identified(&self, id: &Identifier) -> Result<Option<VaultPath>, LibraryError> {
        let page = match id.kind {
            IdentifierKind::Arxiv => format!("https://arxiv.org/abs/{}", id.value),
            IdentifierKind::Pmid => pubmed_url(&id.value),
            _ => id.value.clone(),
        };
        let sought = match id.kind {
            IdentifierKind::Doi => Sought { doi: Some(&id.value), ..Sought::default() },
            IdentifierKind::Isbn => Sought { isbn: Some(&id.value), ..Sought::default() },
            _ => Sought { url: Some(&page), ..Sought::default() },
        };
        self.find_existing_on_disk(&sought, None)
    }

    /// The same, from properties already read.
    pub fn identifier_in(&self, p: &Properties) -> Option<Identifier> {
        let settings = self.settings();
        let field = |key| as_text(p.get(settings.prop(key)));
        if let Some(doi) = normalize_doi(&field(PropertyKey::Doi)) {
            return Some(Identifier::new(IdentifierKind::Doi, &doi));
        }
        if let Some(isbn) = normalize_isbn(&field(PropertyKey::Isbn)) {
            return Some(Identifier::new(IdentifierKind::Isbn, &isbn));
        }
        let url = field(PropertyKey::Url);
        re!("(?i)^https?://").is_match(trim(&url)).then(|| Identifier::new(IdentifierKind::Url, trim(&url)))
    }

    /// The reference with the same DOI, ISBN (either form) or any of its URLs.
    pub fn find_existing(
        &self,
        sought: &Sought,
        except: Option<&VaultPath>,
    ) -> Result<Option<VaultPath>, LibraryError> {
        self.find(sought, except, false)
    }

    /// `find_existing`, and the notes the index has not read yet are read from the disk. One that another
    /// device filed can arrive by sync right before a capture here; to ask under `exclusive`.
    pub fn find_existing_on_disk(
        &self,
        sought: &Sought,
        except: Option<&VaultPath>,
    ) -> Result<Option<VaultPath>, LibraryError> {
        self.find(sought, except, true)
    }

    fn find(&self, sought: &Sought, except: Option<&VaultPath>, disk: bool) -> Result<Option<VaultPath>, LibraryError> {
        let want = Identity::new(sought, &[]);
        if want.is_empty() {
            return Ok(None);
        }
        let is_it = |r: &Reservation| is_other(&r.note, except) && want.same(&r.identity);
        if let Some(note) = self.reserved(|r| is_it(r).then(|| r.note.clone())) {
            return Ok(Some(note));
        }
        let settings = self.settings();
        let mut unknown = Vec::new();
        for note in self.reference_files()?.into_iter().filter(|n| is_other(n, except)) {
            let p = self.properties(&note);
            if want.same(&Identity::of_note(&p, &settings)) {
                return Ok(Some(note));
            }
            if p.as_slice().is_empty() {
                unknown.push(note);
            }
        }
        // A note that cannot be read has no identity; it must not stop a capture.
        let read = |note: &VaultPath| self.read_properties(note).ok();
        let is_it = |note: &VaultPath| read(note).is_some_and(|p| want.same(&Identity::of_note(&p, &settings)));
        Ok(unknown.into_iter().filter(|_| disk).find(is_it))
    }

    /// A completed reference whose title and family names `same` recognises: a Kindle edition's ISBN is
    /// usually not that of the edition in the library.
    pub fn find_same_book(
        &self,
        same: impl Fn(&str, &[String]) -> bool,
        except: Option<&VaultPath>,
    ) -> Result<Option<VaultPath>, LibraryError> {
        let is_it = |note: &VaultPath| {
            // Without a citekey it is another note still waiting to be completed.
            if !is_other(note, except) || self.citekey_of(note).is_empty() {
                return false;
            }
            let inputs = self.key_inputs(note);
            same(&inputs.title, &inputs.family_names)
        };
        Ok(self.reference_files()?.into_iter().find(is_it))
    }

    /// Every key in use, whatever its case: those of the notes, and their file names.
    fn taken_keys(&self, except: Option<&VaultPath>) -> Result<std::collections::HashSet<String>, LibraryError> {
        let (now, name) = (self.clock().now_ms(), self.prop(PropertyKey::Citekey));
        let mut keys = std::collections::HashSet::new();
        for r in self.reservations().iter() {
            if r.until > now && is_other(&r.note, except) && self.vault().exists(&r.note) {
                keys.insert(key_of(&r.citekey));
            }
        }
        for note in self.reference_files()?.iter().filter(|n| is_other(n, except)) {
            keys.insert(key_of(note.stem()));
            keys.insert(key_of(&as_text(self.properties(note).get(&name))));
        }
        Ok(keys)
    }

    pub fn citekey_taken(&self, key: &str, except: Option<&VaultPath>) -> Result<bool, LibraryError> {
        Ok(self.taken_keys(except)?.contains(&key_of(key)))
    }

    /// The citekey the settings give a source, whether or not it is in use.
    pub(super) fn plain_citekey(&self, inputs: &KeyInputs) -> Result<String, LibraryError> {
        let input = CitekeyInput { title: &inputs.title, authors: &inputs.family_names, year: inputs.year };
        generate_citekey(&input, &self.settings().citekey_pattern)
    }

    /// The citekey the settings give a source, with a letter when it is in use: `smith2020a`.
    pub fn make_citekey(&self, inputs: &KeyInputs, except: Option<&VaultPath>) -> Result<String, LibraryError> {
        let key = self.plain_citekey(inputs)?;
        let taken = self.taken_keys(except)?;
        disambiguate(&key, |k| taken.contains(&key_of(k)))
    }
}
