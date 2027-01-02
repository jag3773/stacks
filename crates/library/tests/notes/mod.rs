#![allow(dead_code)]

use library::{
    citation::{CslItem, note_to_csl},
    properties::PropertyNames,
};
use logic::front::PropertyValue;

pub type Properties = Vec<(String, PropertyValue)>;

pub fn properties(json: serde_json::Value) -> Properties {
    let value = |v: &serde_json::Value| match v {
        serde_json::Value::Array(items) => {
            PropertyValue::List(items.iter().map(|i| i.as_str().unwrap().to_string()).collect())
        }
        serde_json::Value::Number(n) => PropertyValue::Number(n.as_f64().unwrap()),
        other => PropertyValue::Text(other.as_str().unwrap().to_string()),
    };
    json.as_object().unwrap().iter().map(|(name, v)| (name.clone(), value(v))).collect()
}

pub fn item(json: serde_json::Value) -> CslItem {
    note_to_csl(&properties(json), &PropertyNames::default()).unwrap()
}
