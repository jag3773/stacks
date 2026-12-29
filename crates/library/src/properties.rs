//! The fields of a source, and the property that holds each one. A field is written only when a source
//! has a value for it, so a book never carries an empty volume.

use logic::lang::tr;
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeMap};
use serde_json::{Map, Value};

/// Declares the fields once: the name in settings, the name a vault uses by default, the label, and the
/// label in French.
macro_rules! property_keys {
    ($($key:ident $name:literal $default:literal $label:literal $french:literal;)*) => {
        /// A field the library reads and writes.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum PropertyKey { $($key,)* }

        impl PropertyKey {
            /// Every field, in the order they are shown and written.
            pub const ALL: &[PropertyKey] = &[$(PropertyKey::$key,)*];

            /// The field's name in the settings file.
            pub fn as_str(self) -> &'static str {
                match self { $(PropertyKey::$key => $name,)* }
            }

            /// The property that holds the field, unless the vault says otherwise.
            pub fn default_name(self) -> &'static str {
                match self { $(PropertyKey::$key => $default,)* }
            }

            /// The label a base gives the field's property. It is part of the format, in any language:
            /// `field_map` finds the field again by it.
            pub fn label(self) -> &'static str {
                match self { $(PropertyKey::$key => $label,)* }
            }

            /// The label shown in the interface.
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

/// The fields that hold people, as lists of names (see `names`).
pub const PEOPLE_KEYS: &[PropertyKey] =
    &[PropertyKey::Authors, PropertyKey::Editors, PropertyKey::Translators, PropertyKey::Contributors];

/// The plain text fields, copied as they are from a source into the note.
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

/// The property of the vault that holds each field.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyNames {
    /// One name for each field of `PropertyKey::ALL`, in its order.
    names: Vec<String>,
    /// Fields of another version, kept as they are.
    extra: Map<String, Value>,
}

impl Default for PropertyNames {
    fn default() -> Self {
        let names = PropertyKey::ALL.iter().map(|k| k.default_name().to_string()).collect();
        PropertyNames { names, extra: Map::new() }
    }
}

impl PropertyNames {
    /// The property of a field. A field whose name was emptied goes by its own.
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

    /// Every field with its property, in order.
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
    /// A name that is missing or is not a text is the default one.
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
