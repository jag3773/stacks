//! The names and dates of CSL.

use serde_json::Value;

use crate::{
    importers::record::json_str,
    js::{self, trim},
    metadata::dates::parse_date,
    names::PersonName,
    text::json_text,
};

/// A name of CSL.
pub fn csl_name(v: &Value) -> Option<PersonName> {
    let literal = |name: String| PersonName { literal: Some(name), ..PersonName::default() };
    let Value::Object(name) = v else {
        return v.as_str().and(json_str(Some(v))).map(literal);
    };
    let part = |key: &str| json_str(name.get(key));
    if let Some(whole) = part("literal") {
        return Some(literal(whole));
    }
    let given = part("given");
    let Some(family) = part("family") else { return given.map(literal) };
    let particles: Vec<String> =
        ["dropping-particle", "non-dropping-particle"].iter().filter_map(|key| part(key)).collect();
    Some(PersonName {
        given,
        family: Some(family),
        particle: Some(particles.join(" ")).filter(|p| !p.is_empty()),
        suffix: part("suffix"),
        literal: None,
    })
}

/// `Number(v)`, for a part of a date.
fn number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Object(_) => f64::NAN,
        Value::String(_) | Value::Array(_) => {
            let text = json_text(v);
            let digits = trim(&text);
            if digits.is_empty() { 0. } else { digits.parse().unwrap_or(f64::NAN) }
        }
    }
}

/// A date of CSL as ISO: `{"date-parts": [[2021, 5, 4]]}`, `{"raw": "…"}`, `{"literal": "…"}` or a text.
pub fn csl_date_to_iso(v: &Value) -> Option<String> {
    let date = match v {
        Value::String(_) | Value::Number(_) => return parse_date(&json_text(v)),
        other => other.as_object()?,
    };
    if let Some(parts) = date.get("date-parts").and_then(|parts| parts.get(0)).and_then(Value::as_array) {
        // A part that is missing, zero or not a number is not known.
        let part = |i: usize| parts.get(i).map(number).filter(|n| *n != 0. && !n.is_nan());
        let two = |n: f64| format!("{:0>2}", js::number(n));
        if let Some(year) = parts.first().map(number).filter(|year| year.is_finite()) {
            let year = js::number(year);
            return match (part(1), part(2)) {
                (Some(month), Some(day)) => parse_date(&format!("{year}-{}-{}", two(month), two(day))),
                (Some(month), None) => parse_date(&format!("{year}-{}", two(month))),
                _ => parse_date(&year),
            };
        }
    }
    parse_date(&json_str(date.get("raw")).or_else(|| json_str(date.get("literal")))?)
}
