use std::collections::{HashMap, HashSet};

use logic::path::VaultPath;

use crate::{
    js::is_space,
    properties::{PropertyKey, PropertyNames},
    traits::{LibraryError, VaultAccess},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseFields {
    pub properties: Vec<String>,
    pub display_names: Vec<(String, String)>,
    pub folder: Option<VaultPath>,
}

impl BaseFields {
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
        Published => &["date", "datePublished", "publishDate", "publicationDate", "pubDate", "issued", "releaseDate"],
        Publisher => &["publishedBy"],
        Place => &["publisherPlace", "publisher-place", "location", "city"],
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

fn plain(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| !is_space(*c) && !matches!(c, '-' | '_')).collect()
}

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
