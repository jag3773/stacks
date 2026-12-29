//! Notes from a web clipper: the page is looked up, and what the clipper saved fills the rest.

use logic::{front::PropertyValue, path::VaultPath};

use super::{Inbox, Outcome};
use crate::{
    automatic::Mode,
    citekey::family_from_full_name,
    identifiers::{Identifier, IdentifierKind, normalize_doi},
    js::{re, trim},
    library::{Completion, Properties, Sought},
    metadata::{
        dates::{parse_date, year_of},
        found::{length, truncated},
        lookup::{fill_gaps, lookup, lookup_book_by_title},
        types::{ReferenceData, SplitNames},
    },
    network::NetworkTracker,
    properties::{PropertyKey, PropertyNames},
    settings::Settings,
    text::as_text,
    traits::LibraryError,
};

/// The page a clip is of: the first web address the settings' properties hold, alone or in a list.
fn clip_url(p: &Properties, settings: &Settings) -> Option<String> {
    let address = |text: &&String| re!("(?i)^https?://").is_match(text);
    settings.url_properties.iter().find_map(|name| match p.get(name) {
        PropertyValue::Text(url) => Some(url).filter(address).cloned(),
        PropertyValue::List(items) => items.iter().find(address).cloned(),
        _ => None,
    })
}

/// An address can be typed in the place of this value: there is none, or it was meant as an address and is not a whole
/// one (`quiet.example/page`, `htp://quiet.example`). In doubt it is something else, which nobody may type over unaware.
fn awaits_address(v: &PropertyValue) -> bool {
    let PropertyValue::Text(text) = v else { return *v == PropertyValue::Null };
    // The name of a site is in small letters: `J.Smith` is someone.
    let meant = re!(r"^(?:(?i:ht{1,3}ps?):?/*)?(?:[a-z0-9-]+\.)+[a-z]{2,}(?::\d+)?(?:[/?#]\S*)?$").is_match(text);
    // The name of a file looks like that of a site.
    let file =
        re!(r"(?i)\.(?:pdf|epub|mobi|azw3?|md|txt|rtf|docx?|odt|html?|bib|ris|csv|png|jpe?g|svg)$").is_match(text);
    text.is_empty() || meant && !file
}

/// The DOI a clipper read from the page (`citation_doi`).
fn clip_doi(p: &Properties, settings: &Settings) -> Option<String> {
    let doi = match p.get(settings.prop(PropertyKey::Doi)) {
        PropertyValue::Null => p.get("doi"),
        doi => doi,
    };
    normalize_doi(&single(doi))
}

impl Inbox {
    /// The property where the address of a note goes, when the note has none: one of the settings' that waits for it,
    /// otherwise the first that the note does not have. `None` for a note that has an address, whose properties cannot
    /// be read, or where each of these properties holds something else.
    pub fn address_property(&self, note: &VaultPath) -> Option<String> {
        let settings = self.library.settings();
        let clipped = self.library.read_properties(note).ok()?;
        if clip_url(&clipped, &settings).is_some() {
            return None;
        }
        let names = &settings.url_properties;
        let there = names.iter().find(|name| clipped.contains(name) && awaits_address(clipped.get(name)));
        there.or_else(|| names.iter().find(|name| !clipped.contains(name))).cloned()
    }

    pub(super) async fn process_note(&self, note: &VaultPath, mode: Mode) -> Result<Outcome, LibraryError> {
        let (library, settings) = (&self.library, self.library.settings());
        let clipped = library.read_properties(note)?;
        let Some(url) = clip_url(&clipped, &settings) else { return Ok(Outcome::NoUrl) };
        let doi = clip_doi(&clipped, &settings);
        let (clock, options) = (library.clock(), library.lookup_options());

        let net = NetworkTracker::new(&*self.http);
        let mut data = lookup(&Identifier::new(IdentifierKind::Url, &url), &net, clock, &options).await.data;
        if data.is_none() && net.unreachable() {
            return Ok(Outcome::Offline);
        }
        // The DOI finds the work even when the site turns programs away.
        if let Some(doi) = &doi
            && data.as_ref().is_none_or(|d| d.doi.is_none())
        {
            let work = lookup(&Identifier::new(IdentifierKind::Doi, doi), &*self.http, clock, &options).await.data;
            data = work.or(data);
        }
        // What the clipper saved was read in the browser, so it is there even for a site that blocks
        // programs: it fills the gaps, or stands in for the lookup.
        let clip = from_clip(&clipped, &settings.property_names, note.stem());
        let looked_up = data.is_some();
        let mut basis = data.map_or_else(|| clip.clone(), |data| fill_from_clip(data, &clip));
        basis.url.get_or_insert_with(|| url.clone());
        // The page of a book that came back without the book, for a robot check.
        if basis.kind == "book" && basis.isbn.is_none() && basis.date.is_none() {
            let book = lookup_book_by_title(&basis.title, &basis.authors, &*self.http, clock, &options).await.data;
            if let Some(book) = book {
                basis = fill_from_catalog(basis, &book);
            }
        }

        let library = library.exclusive().await?;
        if !self.is_waiting(note, mode) {
            return Ok(Outcome::NotWaiting);
        }
        let now = library.read_properties(note)?;
        if clip_url(&now, &settings).as_ref() != Some(&url) || clip_doi(&now, &settings) != doi {
            return Ok(Outcome::Changed);
        }
        // The page itself is sought too: what the lookup found may have another address.
        let page = Sought { url: Some(&url), ..Sought::default() };
        for sought in [Sought::from(&basis), page] {
            if let Some(known) = library.find_existing_on_disk(&sought, Some(note))? {
                return Ok(Outcome::Duplicate(known));
            }
        }
        // The note keeps the property its address came from, so another clip of the page is recognised.
        let what = Completion {
            data: Some(&basis),
            status: Some(&settings.clip_status),
            capture_urls: &[&url],
            clipped: looked_up.then_some(&clipped),
        };
        library.complete(note, &what).map(Outcome::Filed)
    }
}

/// A property as one text; a list has none.
fn single(v: &PropertyValue) -> String {
    match v {
        PropertyValue::Text(_) | PropertyValue::Number(_) => trim(&as_text(v)).to_string(),
        _ => String::new(),
    }
}

/// The names in a property: a list, a text of `[[links]]`, or one plain name.
fn names(v: &PropertyValue) -> Vec<String> {
    let items = match v {
        PropertyValue::List(items) => items.iter().map(|i| trim(i).to_string()).collect(),
        one => vec![single(one)],
    };
    let link = re!(r"\[\[([^\]|#]+)(?:[|#][^\]]*)?\]\]");
    let split = |item: String| {
        let links: Vec<String> = link.captures_iter(&item).map(|m| trim(&m[1]).to_string()).collect();
        if links.is_empty() { vec![item] } else { links }
    };
    items.into_iter().flat_map(split).filter(|name| !name.is_empty()).collect()
}

/// The metadata a clipper wrote in a note, under the library's names or under Web Clipper's own (`title`,
/// `author`, `published`, `description`).
pub fn from_clip(p: &Properties, own: &PropertyNames, fallback_title: &str) -> ReferenceData {
    let first = |key: PropertyKey, others: &[&str]| -> &PropertyValue {
        let all = std::iter::once(own.get(key)).chain(others.iter().copied()).map(|name| p.get(name));
        let filled = |v: &&PropertyValue| match v {
            PropertyValue::List(items) => !items.is_empty(),
            one => !single(one).is_empty(),
        };
        all.into_iter().find(filled).unwrap_or(&PropertyValue::Null)
    };
    let text = |v: &PropertyValue| Some(single(v)).filter(|s| !s.is_empty());
    let authors = names(first(PropertyKey::Authors, &["author", "authors", "creator"]));
    let date = parse_date(&single(first(PropertyKey::Published, &["published", "date"])));
    ReferenceData {
        kind: "webpage".to_string(),
        title: text(first(PropertyKey::Title, &["title"])).unwrap_or_else(|| fallback_title.to_string()),
        family_names: authors.iter().map(|name| family_from_full_name(name)).collect(),
        authors,
        year: date.as_deref().and_then(year_of),
        date,
        abstract_text: text(first(PropertyKey::Abstract, &["description", "abstract", "summary"])),
        source: "note".to_string(),
        ..ReferenceData::default()
    }
}

/// A looked-up source, with the authors, date and abstract it lacks taken from the clip. An abstract cut
/// short gives way to a longer one the clipper saved.
pub fn fill_from_clip(mut found: ReferenceData, clip: &ReferenceData) -> ReferenceData {
    // A page without a title comes back with its address in its place.
    if re!("(?i)^https?://").is_match(&found.title) && !clip.title.is_empty() {
        found.title.clone_from(&clip.title);
    }
    fill_byline(&mut found, clip);
    let cut = found.abstract_text.as_deref().filter(|a| truncated(a)).map(length);
    let fuller = clip.abstract_text.as_deref().filter(|a| cut.is_some_and(|cut| !truncated(a) && length(a) > cut));
    if found.abstract_text.is_none() || fuller.is_some() {
        found.abstract_text.clone_from(&clip.abstract_text);
    }
    found
}

/// Takes the authors and the date from another record, where there are none.
pub(super) fn fill_byline(found: &mut ReferenceData, more: &ReferenceData) {
    if found.authors.is_empty() && !more.authors.is_empty() {
        found.authors.clone_from(&more.authors);
        found.family_names.clone_from(&more.family_names);
        found.names = SplitNames { authors: Vec::new(), ..std::mem::take(&mut found.names) };
    }
    if found.date.is_none() && more.date.is_some() {
        found.date.clone_from(&more.date);
        found.year = found.year.or(more.year);
    }
}

/// A book with its gaps filled from its record in a catalogue, and the record's title in place of one that
/// was cut short.
pub fn fill_from_catalog(found: ReferenceData, book: &ReferenceData) -> ReferenceData {
    let mut out = fill_gaps(found, book);
    out.isbn = out.isbn.or_else(|| book.isbn.clone());
    if truncated(&out.title) && !book.title.is_empty() {
        out.title.clone_from(&book.title);
    }
    out
}
