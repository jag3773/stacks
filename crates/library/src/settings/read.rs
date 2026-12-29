//! Reads a settings file that may be old, from a newer version, or edited by hand.

use logic::lang::tr;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use super::{App, BibFormat, CiteFormat, CollectionRule, SentRecord, Settings};
use crate::{attachments::parse_format_list, js::trim, traits::LibraryError};

type Object = Map<String, Value>;

/// The settings of a file; `automations` is what `app.automations` is when the file does not say.
pub fn settings(text: &str, automations: bool) -> Result<Settings, LibraryError> {
    let invalid = |why: String| {
        let what = tr("these settings cannot be read", "ces réglages ne peuvent pas être lus");
        LibraryError::Invalid(format!("{what}: {why}"))
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut saved = match serde_json::from_str(text) {
        Ok(Value::Object(saved)) => saved,
        Ok(_) => return Err(invalid(tr("not a JSON object", "pas un objet JSON").to_string())),
        Err(e) => return Err(invalid(e.to_string())),
    };
    let defaults = Settings { app: App { automations, ..App::default() }, ..Settings::default() };
    let legacy_pdf = legacy_pdf_property(&mut saved);
    let mut merged = merge(saved, &object(&defaults));
    known_or_default::<BibFormat>(&mut merged, "exportFormat", &defaults.export_format);
    known_or_default::<CiteFormat>(&mut merged, "citeFormat", &defaults.cite_format);
    let blank_record = object(&SentRecord::default());
    keep_entries(&mut merged, "tabletSent", |record| match record {
        Value::Object(record) => Some(Value::Object(merge(record, &blank_record))),
        _ => None,
    });
    for import in ["zoteroImport", "bibliographyImport"] {
        if let Some(Value::Object(choices)) = merged.get_mut(import) {
            let readable = |rule: &Value| serde_json::from_value::<CollectionRule>(rule.clone()).is_ok();
            keep_entries(choices, "collections", |rule| Some(rule).filter(readable));
        }
    }
    let mut s: Settings = serde_json::from_value(Value::Object(merged)).map_err(|e| invalid(e.to_string()))?;
    s.legacy_pdf_property = legacy_pdf.unwrap_or(defaults.legacy_pdf_property);
    s.preferred_formats = parse_format_list(&s.preferred_formats);
    if s.health_stale_days < 0. {
        s.health_stale_days = defaults.health_stale_days;
    }
    // With no folder of its own, every note of the vault would be a source that automations could rename
    // and move.
    if matches!(trim(&s.references_folder), "" | "/") {
        s.references_folder = defaults.references_folder;
    }
    Ok(s)
}

/// The field `pdf` is gone: its files are among the attachments. A file from before then says which
/// property held it, so that notes which still have it are read.
fn legacy_pdf_property(saved: &mut Object) -> Option<String> {
    let old_field = match saved.get_mut("propertyNames") {
        Some(Value::Object(names)) => names.shift_remove("pdf"),
        _ => None,
    };
    let named = |v: Option<&Value>| v?.as_str().map(trim).filter(|s| !s.is_empty()).map(String::from);
    named(saved.get("legacyPdfProperty")).or_else(|| named(old_field.as_ref()))
}

fn object(v: &impl Serialize) -> Object {
    match serde_json::to_value(v) {
        Ok(Value::Object(map)) => map,
        _ => Object::new(),
    }
}

/// `saved` over `defaults`: a value whose type is not the default's is dropped for it, at any depth. Keys
/// that have no default stay.
fn merge(mut saved: Object, defaults: &Object) -> Object {
    let mut out = Object::new();
    for (key, default) in defaults {
        let value = match (saved.shift_remove(key), default) {
            (Some(Value::Object(inner)), Value::Object(inner_defaults)) => Value::Object(merge(inner, inner_defaults)),
            // Every list of the settings is a list of texts.
            (Some(Value::Array(items)), Value::Array(_)) => {
                Value::Array(items.into_iter().filter(Value::is_string).collect())
            }
            (Some(v @ Value::String(_)), Value::String(_))
            | (Some(v @ Value::Bool(_)), Value::Bool(_))
            | (Some(v @ Value::Number(_)), Value::Number(_)) => v,
            _ => default.clone(),
        };
        out.insert(key.clone(), value);
    }
    out.extend(saved);
    out
}

/// Puts back the default of a choice that is not one of `T`'s.
fn known_or_default<T: DeserializeOwned + Serialize>(settings: &mut Object, key: &str, default: &T) {
    if let Some(value) = settings.get_mut(key)
        && serde_json::from_value::<T>(value.clone()).is_err()
        && let Ok(default) = serde_json::to_value(default)
    {
        *value = default;
    }
}

/// Passes each entry of the object at `key` through `keep`, which may drop it.
fn keep_entries(settings: &mut Object, key: &str, keep: impl Fn(Value) -> Option<Value>) {
    if let Some(Value::Object(entries)) = settings.get_mut(key) {
        let all = std::mem::take(entries);
        entries.extend(all.into_iter().filter_map(|(name, value)| Some((name, keep(value)?))));
    }
}
