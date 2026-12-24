//! JavaScript's own rules on text, checked against what Node.js gives.

use library::js::{collapse_space, decode_uri, decode_uri_component, encode_uri, number, regex, trim};

#[test]
fn numbers_read_as_javascript_writes_them() {
    for (n, said) in [
        (-0., "0"),
        (1.5, "1.5"),
        (1e20, "100000000000000000000"),
        (1e21, "1e+21"),
        (1.25e-7, "1.25e-7"),
        (0.000001, "0.000001"),
        (f64::NAN, "NaN"),
        (f64::NEG_INFINITY, "-Infinity"),
    ] {
        assert_eq!(number(n), said);
    }
}

#[test]
fn spaces_are_the_ones_javascript_knows() {
    // A byte-order mark is a space for JavaScript; the C1 "next line" is not.
    assert_eq!(trim("\u{feff}\u{a0} a \u{85}\n"), "a \u{85}");
    assert_eq!(collapse_space(" a\n\t b\u{3000}c "), "a b c");
}

#[test]
fn urls_are_encoded_and_decoded_as_javascript_does() {
    assert_eq!(encode_uri("a b/é(1)#x%"), "a%20b/%C3%A9(1)#x%25");
    assert_eq!(decode_uri_component("a%20%C3%A9%23").as_deref(), Some("a é#"));
    // What `encodeURI` would not have escaped stays as it is written.
    assert_eq!(decode_uri("a%20b%23%2f").as_deref(), Some("a b%23%2f"));
    for broken in ["%", "%4", "%zz", "%C3", "%C3é", "%FF"] {
        assert_eq!(decode_uri(broken), None, "{broken}");
    }
}

#[test]
fn patterns_mean_what_they_mean_in_javascript() {
    // Digits and word characters are ASCII, and `\b` stands between them and the rest.
    assert!(!regex(r"^\d$").is_match("\u{663}") && !regex(r"^\w$").is_match("é"));
    assert!(regex(r"é\bx").is_match("éx"));
    // Inside a class too, and an escaped backslash is no shorthand.
    assert!(regex(r"^[\s-]+$").is_match("\u{feff}-\u{a0}") && !regex(r"^[^\S]$").is_match("\u{85}"));
    assert!(regex(r"^\\s$").is_match("\\s"));
    // A dot stops at every line end, and is a dot in a class.
    assert!(!regex("^.$").is_match("\r") && !regex("^[.]$").is_match("a"));
}
