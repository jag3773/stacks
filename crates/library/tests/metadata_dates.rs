//! Publication dates and the small helpers every metadata source uses. The dates are the cases of the
//! plugin's `web.test.ts` on `parseDate`.

use library::metadata::{
    dates::{date_from_ms, parse_date, year_of},
    types::{citekey_families, join_title, strip_tags, year_from},
};

#[test]
fn dates_as_pages_write_them_become_iso() {
    for (written, iso) in [
        ("2021-05-04T00:00:00Z", Some("2021-05-04")),
        ("2020/05/01", Some("2020-05-01")),
        ("May 4, 2021", Some("2021-05-04")),
        ("May 04, 2021", Some("2021-05-04")),
        ("4 May 2021", Some("2021-05-04")),
        ("Sept. 3, 2020", Some("2020-09-03")),
        ("First published May 4, 2021", Some("2021-05-04")),
        ("March 2019", Some("2019-03")),
        ("2019-03", Some("2019-03")),
        ("c. 1999", Some("1999")),
        ("2021-13-40", Some("2021")),
        ("Feb 30, 2021", Some("2021-02")),
        ("2024-02-29", Some("2024-02-29")),
        ("2021-05-123", Some("2021-05")),
        ("2021-123", Some("2021")),
        ("nothing", None),
        ("", None),
        ("0999-01-01", None),
    ] {
        assert_eq!(parse_date(written).as_deref(), iso, "{written}");
    }
    assert_eq!(date_from_ms(1620111600000.).as_deref(), Some("2021-05-04"));
    assert_eq!(date_from_ms(-1.).as_deref(), Some("1969-12-31"));
    for bad in [f64::NAN, f64::INFINITY, 1e300] {
        assert_eq!(date_from_ms(bad), None);
    }
}

#[test]
fn the_year_of_a_date() {
    assert_eq!([year_of("2021-05"), year_of("999"), year_of("é"), year_of("")], [Some(2021), None, None, None]);
    assert_eq!(year_from("published 1987, again 2001"), Some(1987));
    assert_eq!(year_from("no 21001"), None);
}

#[test]
fn text_from_sources_is_cleaned() {
    assert_eq!(strip_tags("<p>A &amp; B&nbsp;<i>c</i></p>\n").as_deref(), Some("A & B c"));
    assert_eq!(strip_tags("<p></p>"), None);
    assert_eq!(join_title(" Walden ", "or, Life in the Woods"), "Walden: or, Life in the Woods");
    assert_eq!(join_title("Walden: A Life", "a life"), "Walden: A Life");
}

#[test]
fn a_citekey_takes_the_editors_when_there_is_no_author() {
    let people = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(citekey_families(&people(&["Jane Doe"]), &people(&["Bo Chen"])), ["Doe"]);
    assert_eq!(citekey_families(&[], &people(&["Bo Chen"])), ["Chen"]);
}
