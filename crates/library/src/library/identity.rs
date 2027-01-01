use logic::{front::PropertyValue, path::VaultPath};

use super::{KeyInputs, Library, Properties};
use crate::{
    citekey::{CitekeyInput, disambiguate, generate_citekey},
    identifiers::{Identifier, IdentifierKind, canonical_isbn, normalize_doi, normalize_isbn},
    js::{re, trim},
    metadata::{pubmed::pubmed_url, types::ReferenceData},
    properties::PropertyKey,
    settings::Settings,
    text::{as_text, web_address},
    traits::LibraryError,
};

const RESERVATION_MS: u64 = 10_000;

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

pub(super) struct Reservation {
    pub note: VaultPath,
    citekey: String,
    identity: Identity,
    until: u64,
}

fn is_other(note: &VaultPath, except: Option<&VaultPath>) -> bool {
    except.is_none_or(|e| e != note && e.fold_key() != note.fold_key())
}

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

    fn reserved<T>(&self, pick: impl Fn(&Reservation) -> Option<T>) -> Option<T> {
        let now = self.clock().now_ms();
        self.reservations().iter().rev().filter(|r| r.until > now && self.vault().exists(&r.note)).find_map(pick)
    }

    pub fn citekey_of(&self, note: &VaultPath) -> String {
        self.reserved(|r| (r.note == *note).then(|| r.citekey.clone()))
            .unwrap_or_else(|| trim(&as_text(self.properties(note).get(&self.prop(PropertyKey::Citekey)))).to_string())
    }

    pub fn identifier_of(&self, note: &VaultPath) -> Option<Identifier> {
        self.identifier_in(&self.properties(note))
    }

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

    pub fn identifier_in(&self, p: &Properties) -> Option<Identifier> {
        let settings = self.settings();
        let field = |key| as_text(p.get(settings.prop(key)));
        if let Some(doi) = normalize_doi(&field(PropertyKey::Doi)) {
            return Some(Identifier::new(IdentifierKind::Doi, &doi));
        }
        if let Some(isbn) = normalize_isbn(&field(PropertyKey::Isbn)) {
            return Some(Identifier::new(IdentifierKind::Isbn, &isbn));
        }
        web_address(p.get(settings.prop(PropertyKey::Url))).map(|url| Identifier::new(IdentifierKind::Url, url))
    }

    pub fn find_existing(
        &self,
        sought: &Sought,
        except: Option<&VaultPath>,
    ) -> Result<Option<VaultPath>, LibraryError> {
        self.find(sought, except, false)
    }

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
        let read = |note: &VaultPath| self.read_properties(note).ok();
        let is_it = |note: &VaultPath| read(note).is_some_and(|p| want.same(&Identity::of_note(&p, &settings)));
        Ok(unknown.into_iter().filter(|_| disk).find(is_it))
    }

    pub fn find_same_book(
        &self,
        same: impl Fn(&str, &[String]) -> bool,
        except: Option<&VaultPath>,
    ) -> Result<Option<VaultPath>, LibraryError> {
        let is_it = |note: &VaultPath| {
            if !is_other(note, except) || self.citekey_of(note).is_empty() {
                return false;
            }
            let inputs = self.key_inputs(note);
            same(&inputs.title, &inputs.family_names)
        };
        Ok(self.reference_files()?.into_iter().find(is_it))
    }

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

    pub(super) fn plain_citekey(&self, inputs: &KeyInputs) -> Result<String, LibraryError> {
        let input = CitekeyInput { title: &inputs.title, authors: &inputs.family_names, year: inputs.year };
        generate_citekey(&input, &self.settings().citekey_pattern)
    }

    pub fn make_citekey(&self, inputs: &KeyInputs, except: Option<&VaultPath>) -> Result<String, LibraryError> {
        let key = self.plain_citekey(inputs)?;
        let taken = self.taken_keys(except)?;
        disambiguate(&key, |k| taken.contains(&key_of(k)))
    }
}
