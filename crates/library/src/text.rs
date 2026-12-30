//! Property values and dates as text.

use logic::front::PropertyValue;
use serde_json::Value;

use crate::{js, metadata::http::is_web, traits::Date};

/// A property value as text, as JavaScript's `String()` gives it: a list is joined with bare commas.
/// `PropertyValue::text` is for reading on screen; this one is for comparing and exporting.
pub fn as_text(v: &PropertyValue) -> String {
    match v {
        PropertyValue::Number(n) => js::number(*n),
        PropertyValue::List(items) => items.join(","),
        other => other.text(),
    }
}

/// The web address a property holds: its text, or the first in its list that is one.
pub fn web_address(v: &PropertyValue) -> Option<&str> {
    let texts = match v {
        PropertyValue::Text(text) => std::slice::from_ref(text),
        PropertyValue::List(items) => items,
        _ => &[],
    };
    texts.iter().map(|text| js::trim(text)).find(|text| is_web(text))
}

/// `as_text` for a value of a JSON file. An object is empty: it has no text of its own.
pub fn json_text(v: &Value) -> String {
    match v {
        Value::Null | Value::Object(_) => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        // A whole number too long for a float keeps its digits, where JavaScript rounds them.
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => js::number(f),
            _ => n.to_string(),
        },
        Value::Array(items) => items.iter().map(json_text).collect::<Vec<_>>().join(","),
    }
}

/// A day as `YYYY-MM-DD`, followed by ` HHmm` with a time (hour, minute).
pub fn local_date(day: Date, time: Option<(u8, u8)>) -> String {
    match time {
        Some((hour, minute)) => format!("{day} {hour:02}{minute:02}"),
        None => day.to_string(),
    }
}
