//! The type of a note, and the fields a citation of that type needs.

use super::{HealthNote, HealthReport, MissingFields};
use crate::{
    citation::{csl_type, missing_fields, note_to_csl},
    duplicates::first,
    library::Properties,
    properties::{PropertyKey::*, PropertyNames},
};

pub(super) fn check(n: &HealthNote, p: &Properties, names: &PropertyNames, r: &mut HealthReport) {
    let kind = first(p.get(names.get(Type)));
    if kind.is_empty() {
        r.missing_type.push(n.path.clone());
    } else if csl_type(&kind, false).is_none() {
        r.unknown_type.push((n.path.clone(), kind.clone()));
    }
    // Without a citekey there is no citation at all, which is reported on its own.
    let Some(item) = note_to_csl(p.as_slice(), names) else { return };
    let fields: Vec<String> = missing_fields(&item).into_iter().map(|field| property_of(field, names)).collect();
    if !fields.is_empty() {
        let kind = if kind.is_empty() { "(none)".to_string() } else { kind };
        r.missing_fields.push(MissingFields { path: n.path.clone(), kind, fields });
    }
}

/// The property, or the two, a person fills in for a field of `missing_fields`.
fn property_of(field: &str, names: &PropertyNames) -> String {
    let either = |a, b| format!("{} or {}", names.get(a), names.get(b));
    let name = match field {
        "title" => names.get(Title),
        "author" => names.get(Authors),
        "author or editor" => return either(Authors, Editors),
        "issued" => return either(Published, Year),
        "container-title" => names.get(Journal),
        "publisher" => names.get(Publisher),
        "URL" => names.get(Url),
        other => other,
    };
    name.to_string()
}
