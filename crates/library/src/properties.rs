use logic::lang::tr;
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeMap};
use serde_json::{Map, Value};

macro_rules! property_keys {
    ($($key:ident $name:literal $default:literal $label:literal $french:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum PropertyKey { $($key,)* }

        impl PropertyKey {
            pub const ALL: &[PropertyKey] = &[$(PropertyKey::$key,)*];

            pub fn as_str(self) -> &'static str {
                match self { $(PropertyKey::$key => $name,)* }
            }

            pub fn default_name(self) -> &'static str {
                match self { $(PropertyKey::$key => $default,)* }
            }

            pub fn label(self) -> &'static str {
                match self { $(PropertyKey::$key => $label,)* }
            }

            pub fn shown(self) -> &'static str {
                match self { $(PropertyKey::$key => tr($label, $french),)* }
            }
        }
    };
}

property_keys! {
    Citekey "citekey" "citekey" "Citekey" "Clé de citation";
    Type "type" "type" "Type" "Type";
    Title "title" "title" "Title" "Titre";
    Authors "authors" "authors" "Authors" "Auteurs";
    Editors "editors" "editors" "Editors" "Directeurs de publication";
    Translators "translators" "translators" "Translators" "Traducteurs";
    Contributors "contributors" "contributors" "Other contributors" "Autres contributeurs";
    Year "year" "year" "Year" "Année";
    Published "published" "published" "Date published" "Date de publication";
    Publisher "publisher" "publisher" "Publisher" "Éditeur";
    Place "place" "place" "Place published" "Lieu de publication";
    Journal "journal" "journal" "Journal, book or site" "Revue, livre ou site";
    Volume "volume" "volume" "Volume" "Volume";
    Issue "issue" "issue" "Issue" "Numéro";
    Pages "pages" "pages" "Pages" "Pages";
    Edition "edition" "edition" "Edition" "Édition";
    Series "series" "series" "Series" "Collection éditoriale";
    Isbn "isbn" "isbn" "ISBN" "ISBN";
    Issn "issn" "issn" "ISSN" "ISSN";
    Doi "doi" "doi" "DOI" "DOI";
    Url "url" "url" "URL" "URL";
    Accessed "accessed" "accessed" "Date accessed" "Date de consultation";
    Language "language" "language" "Language" "Langue";
    Abstract "abstract" "abstract" "Abstract" "Résumé";
    Collections "collections" "collections" "Collections" "Collections";
    Status "status" "status" "Reading status" "État de lecture";
    Attachments "attachments" "attachments" "Attachments" "Pièces jointes";
    Added "added" "added" "Date added" "Date d'ajout";
    Zotero "zotero" "zotero" "Zotero link" "Lien Zotero";
    Highlights "highlights" "highlights" "Highlights" "Surlignages";
    LastHighlighted "lastHighlighted" "last_highlighted" "Last highlighted" "Dernier surlignage";
}

pub const PEOPLE_KEYS: &[PropertyKey] =
    &[PropertyKey::Authors, PropertyKey::Editors, PropertyKey::Translators, PropertyKey::Contributors];

pub const TEXT_KEYS: &[PropertyKey] = &[
    PropertyKey::Publisher,
    PropertyKey::Place,
    PropertyKey::Journal,
    PropertyKey::Volume,
    PropertyKey::Issue,
    PropertyKey::Pages,
    PropertyKey::Edition,
    PropertyKey::Series,
    PropertyKey::Issn,
    PropertyKey::Language,
    PropertyKey::Accessed,
];

#[derive(Clone, Debug, PartialEq)]
pub struct PropertyNames {
    names: Vec<String>,
    extra: Map<String, Value>,
}

impl Default for PropertyNames {
    fn default() -> Self {
        let names = PropertyKey::ALL.iter().map(|k| k.default_name().to_string()).collect();
        PropertyNames { names, extra: Map::new() }
    }
}

impl PropertyNames {
    pub fn get(&self, key: PropertyKey) -> &str {
        match self.names.get(key as usize) {
            Some(name) if !name.is_empty() => name,
            _ => key.as_str(),
        }
    }

    pub fn set(&mut self, key: PropertyKey, name: &str) {
        if let Some(slot) = self.names.get_mut(key as usize) {
            *slot = name.to_string();
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (PropertyKey, &str)> {
        PropertyKey::ALL.iter().map(|k| (*k, self.get(*k)))
    }
}

impl Serialize for PropertyNames {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut map = to.serialize_map(None)?;
        for (key, name) in PropertyKey::ALL.iter().zip(&self.names) {
            map.serialize_entry(key.as_str(), name)?;
        }
        for (key, value) in &self.extra {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for PropertyNames {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut names = PropertyNames { extra: Map::deserialize(from)?, ..PropertyNames::default() };
        for key in PropertyKey::ALL {
            if let Some(Value::String(name)) = names.extra.shift_remove(key.as_str()) {
                names.set(*key, &name);
            }
        }
        Ok(names)
    }
}
