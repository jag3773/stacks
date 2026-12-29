//! Property values as text, ported from the plugin's `text.test.ts`.

use library::{
    text::{as_text, json_text, local_date},
    traits::Date,
};
use logic::front::PropertyValue;
use serde_json::json;

#[test]
fn as_text_reads_property_values_as_string_would_but_never_as_object_object() {
    assert_eq!(as_text(&PropertyValue::Null), "");
    assert_eq!(as_text(&"  Title ".into()), "  Title ");
    assert_eq!(as_text(&PropertyValue::Number(2024.)), "2024");
    assert_eq!(as_text(&PropertyValue::Bool(false)), "false");
    assert_eq!(as_text(&vec!["a".to_string(), "1".into()].into()), "a,1");
    assert_eq!(json_text(&json!(null)), "");
    assert_eq!(json_text(&json!(2024)), "2024");
    assert_eq!(json_text(&json!(false)), "false");
    assert_eq!(json_text(&json!(["a", 1, ["b"]])), "a,1,b");
    assert_eq!(json_text(&json!({ "nested": "map" })), "");
    assert_eq!(json_text(&json!([{ "x": 1 }, "y"])), ",y");
}

#[test]
fn local_date_formats_the_local_date_with_an_optional_hhmm_time() {
    let day = Date { year: 2024, month: 1, day: 2 };
    assert_eq!(local_date(day, None), "2024-01-02");
    assert_eq!(local_date(day, Some((9, 5))), "2024-01-02 0905");
}
