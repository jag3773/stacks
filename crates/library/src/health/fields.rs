//! The type of a note, and the fields a citation of that type needs.

use logic::front::PropertyValue;

use super::{HealthNote, HealthReport, MissingFields};
use crate::{
    duplicates::first,
    js::{re, trim},
    library::Properties,
    metadata::dates::parse_date,
    names::names_from_property,
    properties::{
        PropertyKey::{self, *},
        PropertyNames,
    },
};

#[derive(Clone, Copy)]
enum Need {
    Field(PropertyKey),
    AuthorOrEditor,
    Issued,
}

/// What each type needs besides a citekey and a title. An article is in a magazine here; one in a journal
/// needs its authors too.
// ponytail: this is the plugin's table by CSL type (`citation.ts`); use the citation module's when it is there.
fn needs(kind: &str) -> Option<&'static [Need]> {
    use Need::{AuthorOrEditor, Field, Issued};
    Some(match kind {
        "book" => &[AuthorOrEditor, Issued, Field(Publisher)],
        "chapter" => &[Field(Authors), Field(Journal), Issued, Field(Publisher)],
        "article" => &[Field(Journal), Issued],
        "journal article" | "paper" => &[Field(Authors), Field(Journal), Issued],
        "thesis" => &[Field(Authors), Field(Publisher), Issued],
        "report" => &[AuthorOrEditor, Issued],
        "webpage" | "software" => &[Field(Url)],
        "document" | "reference" | "video" | "audio" | "presentation" | "image" => &[],
        _ => return None,
    })
}

/// A field as a citation reads it: the first value, without the brackets and alias of a link.
fn cited(v: &PropertyValue) -> String {
    let text = first(v);
    let link = re!(r"^\[\[([^\]|]*)(?:\|[^\]]*)?\]\]$").captures(&text);
    link.map_or(text.clone(), |c| trim(&c[1]).to_string())
}

pub(super) fn check(n: &HealthNote, p: &Properties, names: &PropertyNames, r: &mut HealthReport) {
    let kind = first(p.get(names.get(Type)));
    if kind.is_empty() {
        r.missing_type.push(n.path.clone());
    } else if kind == "journal article" || needs(&kind).is_none() {
        r.unknown_type.push((n.path.clone(), kind.clone()));
    }
    let get = |key| cited(p.get(names.get(key)));
    // Without a citekey there is no citation at all, which is reported on its own.
    if get(Citekey).is_empty() {
        return;
    }
    let cited_kind = get(Type);
    let in_journal = [Volume, Issue, Issn, Doi].iter().any(|key| !get(*key).is_empty());
    let needed = match cited_kind.as_str() {
        "article" if in_journal => needs("journal article"),
        "journal article" => None,
        kind => needs(kind),
    };
    let has = |key| match key {
        Authors | Editors => !names_from_property(p.get(names.get(key))).is_empty(),
        key => !get(key).is_empty(),
    };
    let either = |a, b| format!("{} or {}", names.get(a), names.get(b));
    let mut fields: Vec<String> = Vec::new();
    if !has(Title) {
        fields.push(names.get(Title).to_string());
    }
    for need in needed.unwrap_or_default() {
        match need {
            Need::Field(key) if !has(*key) => fields.push(names.get(*key).to_string()),
            Need::AuthorOrEditor if !has(Authors) && !has(Editors) => fields.push(either(Authors, Editors)),
            // The full date, or the year when it is all the note has.
            Need::Issued
                if parse_date(&[get(Published), get(Year)].into_iter().find(|d| !d.is_empty()).unwrap_or_default())
                    .is_none() =>
            {
                fields.push(either(Published, Year));
            }
            _ => {}
        }
    }
    if !fields.is_empty() {
        let kind = if kind.is_empty() { "(none)".to_string() } else { kind };
        r.missing_fields.push(MissingFields { path: n.path.clone(), kind, fields });
    }
}
