use logic::{front::PropertyValue, path::VaultPath};

use super::{Library, Properties, properties::is_empty};
use crate::{
    js::re,
    metadata::types::ReferenceData,
    names::{family_of, name_value, names_from_property, parse_name},
    properties::{PEOPLE_KEYS, PropertyKey, TEXT_KEYS},
    settings::{Settings, setting_path},
    template::{DEFAULT_TEMPLATE, TemplateValues, escape_markdown, markdown_safe_url, render_template, safe_filename},
    text::as_text,
    traits::LibraryError,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyInputs {
    pub title: String,
    pub family_names: Vec<String>,
    pub year: Option<i32>,
}

impl From<&ReferenceData> for KeyInputs {
    fn from(data: &ReferenceData) -> Self {
        KeyInputs { title: data.title.clone(), family_names: data.family_names.clone(), year: data.year }
    }
}

impl KeyInputs {
    pub(super) fn of_note(note: &VaultPath, p: &Properties, settings: &Settings) -> KeyInputs {
        let field = |key| p.get(settings.prop(key));
        let authors = names_from_property(field(PropertyKey::Authors));
        let people = if authors.is_empty() { names_from_property(field(PropertyKey::Editors)) } else { authors };
        let title = match field(PropertyKey::Title) {
            PropertyValue::Null => note.stem().to_string(),
            title => as_text(title),
        };
        let year = as_text(field(PropertyKey::Year));
        KeyInputs {
            title,
            family_names: people.iter().map(family_of).filter(|f| !f.is_empty()).collect(),
            year: re!(r"\d{4}").find(&year).and_then(|y| y.as_str().parse().ok()).filter(|y| *y != 0),
        }
    }
}

fn people(data: &ReferenceData, key: PropertyKey) -> (&[String], &[Option<crate::names::PersonName>]) {
    match key {
        PropertyKey::Authors => (&data.authors, &data.names.authors),
        PropertyKey::Editors => (&data.editors, &data.names.editors),
        PropertyKey::Translators => (&data.translators, &data.names.translators),
        PropertyKey::Contributors => (&data.contributors, &data.names.contributors),
        _ => (&[], &[]),
    }
}

fn text_field(data: &ReferenceData, key: PropertyKey) -> Option<&String> {
    match key {
        PropertyKey::Publisher => data.publisher.as_ref(),
        PropertyKey::Place => data.place.as_ref(),
        PropertyKey::Journal => data.journal.as_ref(),
        PropertyKey::Volume => data.volume.as_ref(),
        PropertyKey::Issue => data.issue.as_ref(),
        PropertyKey::Pages => data.pages.as_ref(),
        PropertyKey::Edition => data.edition.as_ref(),
        PropertyKey::Series => data.series.as_ref(),
        PropertyKey::Issn => data.issn.as_ref(),
        PropertyKey::Language => data.language.as_ref(),
        PropertyKey::Accessed => data.accessed.as_ref(),
        _ => None,
    }
}

impl Library {
    pub fn key_inputs(&self, note: &VaultPath) -> KeyInputs {
        KeyInputs::of_note(note, &self.properties(note), &self.settings())
    }

    pub fn format_name(&self, format: &str, citekey: &str, inputs: &KeyInputs) -> String {
        let year = inputs.year.filter(|y| *y != 0).map(|y| y.to_string()).unwrap_or_default();
        let name = format
            .replace("{{citekey}}", citekey)
            .replace("{{title}}", &inputs.title)
            .replace("{{year}}", &year)
            .replace("{{author}}", inputs.family_names.first().map_or("", |f| f));
        let named = [safe_filename(&name), safe_filename(citekey)].into_iter().find(|n| !n.is_empty());
        named.unwrap_or_else(|| "untitled".to_string())
    }

    pub fn people_values(&self, data: &ReferenceData, key: PropertyKey) -> Vec<String> {
        let as_links = self.settings().authors_as_links;
        let (names, split) = people(data, key);
        let value = |(i, name): (usize, &String)| match split.get(i) {
            Some(Some(parts)) => name_value(parts, as_links),
            _ => name_value(&parse_name(name), as_links),
        };
        names.iter().enumerate().map(value).filter(|v| !v.is_empty()).collect()
    }

    pub fn properties_for(&self, data: &ReferenceData, citekey: &str, status: Option<&str>) -> Properties {
        let settings = self.settings();
        let mut out = Properties::default();
        let mut put = |key: PropertyKey, value: PropertyValue| out.set(settings.prop(key), value);
        let text = |s: Option<&str>| s.map_or(PropertyValue::Null, PropertyValue::from);
        put(PropertyKey::Citekey, citekey.into());
        put(PropertyKey::Type, data.kind.as_str().into());
        put(PropertyKey::Title, data.title.as_str().into());
        for key in PEOPLE_KEYS {
            let list = self.people_values(data, *key);
            if !list.is_empty() {
                put(*key, list.into());
            }
        }
        put(PropertyKey::Year, data.year.map_or(PropertyValue::Null, |y| PropertyValue::Number(y.into())));
        for key in TEXT_KEYS {
            put(*key, text(text_field(data, *key).map(String::as_str)));
        }
        put(PropertyKey::Isbn, text(data.isbn.as_deref()));
        put(PropertyKey::Doi, text(data.doi.as_deref()));
        put(PropertyKey::Url, text(data.url.as_deref()));
        put(PropertyKey::Abstract, text(data.abstract_text.as_deref()));
        put(PropertyKey::Status, text(status));
        put(PropertyKey::Added, self.clock().today().to_string().into());
        if let Some(date) = data.date.as_deref().filter(|d| !d.is_empty()) {
            put(PropertyKey::Published, date.into());
        }
        let filled: Vec<_> = out.as_slice().iter().filter(|(_, v)| !is_empty(v)).cloned().collect();
        filled.into()
    }

    pub fn render_body(&self, data: &ReferenceData, citekey: &str) -> Result<String, LibraryError> {
        let template = match setting_path(&self.settings().template_path).filter(|t| self.vault().exists(t)) {
            Some(template) => self.vault().read(&template)?,
            None => DEFAULT_TEMPLATE.to_string(),
        };
        let escaped = |s: &str| PropertyValue::from(escape_markdown(s));
        let list = |names: &[String]| PropertyValue::List(names.iter().map(|n| escape_markdown(n)).collect());
        let mut values = TemplateValues::from([
            ("citekey", citekey.into()),
            ("title", escaped(&data.title)),
            ("type", escaped(&data.kind)),
            ("authors", list(&data.authors)),
            ("editors", list(&data.editors)),
            ("translators", list(&data.translators)),
        ]);
        let texts = [
            ("volume", &data.volume),
            ("issue", &data.issue),
            ("pages", &data.pages),
            ("edition", &data.edition),
            ("place", &data.place),
            ("series", &data.series),
            ("language", &data.language),
            ("accessed", &data.accessed),
            ("published", &data.date),
            ("publisher", &data.publisher),
            ("journal", &data.journal),
            ("doi", &data.doi),
            ("isbn", &data.isbn),
            ("abstract", &data.abstract_text),
        ];
        values.extend(texts.into_iter().filter_map(|(name, text)| Some((name, escaped(text.as_deref()?)))));
        values.extend(data.year.map(|y| ("year", PropertyValue::Number(y.into()))));
        values.extend(data.url.as_deref().and_then(markdown_safe_url).map(|url| ("url", url.into())));
        Ok(render_template(&template, &values))
    }
}
