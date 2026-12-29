//! Which property of a vault holds each field. A `.base` file names the properties it shows, but not
//! what each one means: display names say so first (a base Stacks made records each field there), then
//! exact names, then common synonyms.

use std::collections::{HashMap, HashSet};

use logic::path::VaultPath;

use crate::{
    js::is_space,
    properties::{PropertyKey, PropertyNames},
    traits::{LibraryError, VaultAccess},
};

/// What the library needs of a `.base` file. The reader of bases (`logic::base`) fills it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseFields {
    /// The properties the base refers to, in the order it first does. Not those of `file.` or `formula.`.
    pub properties: Vec<String>,
    /// The properties the base gives a display name, each with that name, in the order of the file.
    pub display_names: Vec<(String, String)>,
    /// The one folder every row must be in, when the base requires exactly one.
    pub folder: Option<VaultPath>,
}

impl BaseFields {
    /// Adds the properties found on the notes of the base's folder, the most used first. A note that
    /// cannot be read adds none.
    pub fn add_properties_of_notes(&mut self, vault: &dyn VaultAccess) -> Result<(), LibraryError> {
        let Some(folder) = &self.folder else { return Ok(()) };
        let mut counts: Vec<(String, usize)> = Vec::new();
        let mut place: HashMap<String, usize> = HashMap::new();
        for note in vault.list(folder)?.iter().filter(|p| p.is_note()) {
            for (name, _) in vault.properties(note).unwrap_or_default() {
                let at = *place.entry(name.clone()).or_insert(counts.len());
                if at == counts.len() {
                    counts.push((name, 0));
                }
                counts[at].1 += 1;
            }
        }
        counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let known: HashSet<String> = self.properties.iter().cloned().collect();
        self.properties.extend(counts.into_iter().map(|(name, _)| name).filter(|name| !known.contains(name)));
        Ok(())
    }
}

/// Other names a vault may use for a field, the most likely first.
fn synonyms(key: PropertyKey) -> &'static [&'static str] {
    use PropertyKey::*;
    match key {
        Citekey => &["citationKey", "citation-key", "citation_key", "key", "id"],
        Type => &["itemType", "item-type", "kind", "category", "format"],
        Title => &["name"],
        Authors => &["author", "creators", "creator", "by"],
        Editors => &["editor", "eds"],
        Translators => &["translator", "translatedBy"],
        Contributors => &["contributor", "otherContributors"],
        Year => &["publicationYear", "yearPublished", "pubYear"],
        // Web Clipper writes the publication date as "published".
        Published => &["date", "datePublished", "publishDate", "publicationDate", "pubDate", "issued", "releaseDate"],
        Publisher => &["publishedBy"],
        Place => &["publisherPlace", "publisher-place", "location", "city"],
        // Not "source": Web Clipper uses that for the address.
        Journal => &["publication", "publicationTitle", "container", "containerTitle", "site", "siteName"],
        Volume => &["vol"],
        Issue => &["number", "no"],
        Pages => &["page", "pageRange"],
        Edition => &["ed"],
        Series => &["seriesTitle", "collectionTitle"],
        Isbn => &["ISBN"],
        Issn => &["ISSN"],
        Doi => &["DOI"],
        Url => &["source", "link", "href", "website"],
        Accessed => &["accessDate", "dateAccessed", "retrieved"],
        Language => &["lang", "inLanguage"],
        // Web Clipper writes the summary of a page as "description"; Zotero calls it abstractNote.
        Abstract => &["description", "abstractNote", "summary", "synopsis"],
        Collections => &["collection", "topics"],
        Status => &["state", "reading", "readingStatus"],
        Attachments => &["files", "attachment"],
        Added => &["created", "dateAdded", "date-added", "added_on"],
        Zotero => &["zoteroLink", "zoteroKey", "select"],
        Highlights => &["annotations", "highlightCount", "annotationCount"],
        LastHighlighted => &["lastAnnotated", "last_annotated", "highlighted"],
    }
}

/// A name without its case, spaces, `-` and `_`.
fn plain(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| !is_space(*c) && !matches!(c, '-' | '_')).collect()
}

/// Finds each field among the properties available. A property holds one field at most; a field with no
/// match keeps its default name.
pub fn match_properties(available: &[String], display_names: &[(String, String)]) -> PropertyNames {
    let mut by_plain: HashMap<String, &str> = HashMap::new();
    for name in available {
        by_plain.entry(plain(name)).or_insert(name);
    }
    let shown: Vec<(&str, String)> = display_names
        .iter()
        .filter(|(name, _)| available.contains(name))
        .map(|(name, display)| (name.as_str(), plain(display)))
        .collect();
    let mut used: HashSet<&str> = HashSet::new();
    let mut found: HashMap<PropertyKey, &str> = HashMap::new();
    for &key in PropertyKey::ALL {
        let wanted = [plain(key.label()), plain(key.as_str())];
        let hit = shown.iter().find(|(name, display)| !used.contains(name) && wanted.contains(display));
        if let Some((name, _)) = hit {
            used.insert(name);
            found.insert(key, name);
        }
    }
    let mut take = |key: PropertyKey, wanted: &str| {
        if !found.contains_key(&key)
            && let Some(name) = by_plain.get(&plain(wanted)).filter(|name| !used.contains(*name))
        {
            used.insert(name);
            found.insert(key, name);
        }
    };
    // Exact names before synonyms, so that a synonym cannot take another field's own name.
    for &key in PropertyKey::ALL {
        take(key, key.as_str());
    }
    for &key in PropertyKey::ALL {
        for synonym in synonyms(key) {
            take(key, synonym);
        }
    }
    let mut names = PropertyNames::default();
    for (key, name) in found {
        names.set(key, name);
    }
    names
}
