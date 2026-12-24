//! How the health check reads a day and writes a link, ported from the plugin's `health.test.ts`.

mod common;

use common::path;
use library::health::{day_of_value, path_link};
use logic::front::PropertyValue;

#[test]
fn a_day_is_read_with_or_without_a_time() {
    let day = Some(logic::dates::day_number((2026, 11, 9)));
    assert_eq!(day_of_value(&"2026-11-09".into()), day);
    assert_eq!(day_of_value(&"2026-11-09 1405".into()), day);
    assert_eq!(day_of_value(&"soon".into()), None);
    assert_eq!(day_of_value(&"2026-99-09".into()), None);
    assert_eq!(day_of_value(&PropertyValue::Null), None);
}

#[test]
fn a_link_has_the_full_path_and_shows_the_name() {
    assert_eq!(path_link(&path("References/smith2020.md")), "[[References/smith2020|smith2020]]");
    assert_eq!(path_link(&path("top.md")), "[[top]]");
    assert_eq!(path_link(&path("R/att/a.pdf")), "[[R/att/a.pdf|a.pdf]]");
}
