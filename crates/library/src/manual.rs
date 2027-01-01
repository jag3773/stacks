use logic::{front::PropertyValue, lang::tr};

use crate::{
    identifiers::{IdentifierKind, detect_identifier},
    js::{collapse_space, trim},
    library::{Properties, is_empty},
    metadata::{
        dates::{parse_date, year_of},
        types::{ReferenceData, SplitNames},
    },
    names::{display_name, family_of, parse_name},
    text::as_text,
    traits::LibraryError,
};

pub const MANUAL_TYPES: &[(&str, &str, &str)] = &[
    ("book", "Book", "Livre"),
    ("chapter", "Book chapter", "Chapitre de livre"),
    ("article", "Article", "Article"),
    ("paper", "Conference paper", "Communication"),
    ("report", "Report", "Rapport"),
    ("thesis", "Thesis", "Thèse"),
    ("document", "Document", "Document"),
    ("presentation", "Talk or sermon", "Exposé ou prédication"),
    ("audio", "Audio or podcast", "Audio ou podcast"),
    ("video", "Video", "Vidéo"),
    ("webpage", "Web page", "Page web"),
    ("reference", "Reference entry", "Article d'encyclopédie"),
    ("image", "Image", "Image"),
];

#[derive(Clone, Debug, Default)]
pub struct ManualInput {
    pub kind: String,
    pub title: String,
    pub authors: String,
    pub date: String,
    pub identifier: String,
}

pub fn manual_reference(input: &ManualInput) -> Result<ReferenceData, LibraryError> {
    let title = collapse_space(&input.title);
    if title.is_empty() {
        let why = tr("Give the reference a title.", "Donnez un titre à la référence.");
        return Err(LibraryError::Invalid(why.to_string()));
    }
    let written = input.authors.split(['\n', ';']).map(trim).filter(|s| !s.is_empty());
    let names: Vec<_> = written.map(parse_name).filter(|n| n.literal.is_some() || n.family.is_some()).collect();
    let date = parse_date(&input.date);
    if date.is_none() && !trim(&input.date).is_empty() {
        return Err(not_one(&input.date, tr("isn't a date or year.", "n'est pas une date ni une année.")));
    }
    let known = MANUAL_TYPES.iter().any(|(kind, ..)| *kind == input.kind);
    let mut data = ReferenceData {
        kind: if known { input.kind.clone() } else { "document".to_string() },
        title,
        authors: names.iter().map(display_name).collect(),
        family_names: names.iter().map(family_of).collect(),
        names: SplitNames { authors: names.into_iter().map(Some).collect(), ..SplitNames::default() },
        year: date.as_deref().and_then(year_of),
        date,
        source: tr("manual entry", "saisie à la main").to_string(),
        ..ReferenceData::default()
    };
    if trim(&input.identifier).is_empty() {
        return Ok(data);
    }
    let Some(id) = detect_identifier(&input.identifier) else {
        let why = tr(
            "doesn't look like an ISBN, DOI, arXiv ID or URL.",
            "ne ressemble pas à un ISBN, un DOI, un numéro arXiv ou une URL.",
        );
        return Err(not_one(&input.identifier, why));
    };
    match id.kind {
        IdentifierKind::Isbn => data.isbn = Some(id.value),
        IdentifierKind::Doi => data.doi = Some(id.value),
        IdentifierKind::Arxiv => data.url = Some(format!("https://arxiv.org/abs/{}", id.value)),
        IdentifierKind::Pmid => data.url = Some(format!("https://pubmed.ncbi.nlm.nih.gov/{}/", id.value)),
        IdentifierKind::Url => data.url = Some(id.value),
    }
    Ok(data)
}

fn not_one(typed: &str, why: &str) -> LibraryError {
    let (open, close) = (tr("\"", "« "), tr("\"", " »"));
    LibraryError::Invalid(format!("{open}{}{close} {why}", trim(typed)))
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldChange {
    pub property: String,
    pub label: String,
    pub current: PropertyValue,
    pub proposed: PropertyValue,
    pub fills: bool,
}

pub fn compare_properties(current: &Properties, proposed: &Properties, fields: &[(&str, &str)]) -> Vec<FieldChange> {
    let mut out = Vec::new();
    for (property, label) in fields {
        let (now, next) = (current.get(property), proposed.get(property));
        if !is_empty(next) && now != next && as_text(now) != as_text(next) {
            out.push(FieldChange {
                property: property.to_string(),
                label: label.to_string(),
                current: now.clone(),
                proposed: next.clone(),
                fills: is_empty(now),
            });
        }
    }
    out
}
