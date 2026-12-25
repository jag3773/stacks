//! Pages made to stall or stop the app.

use library::metadata::{
    html::Page,
    webpage::{MAX_PER_KEY, parse_webpage, read_meta},
};

/// A page whose JSON-LD is this.
fn with_ld(json: &str) -> String {
    format!(r#"<script type="application/ld+json">{json}</script>"#)
}

#[test]
fn a_page_flooded_with_meta_tags_keeps_its_title() {
    let flood = r#"<meta name="author" content="A">"#.repeat(120_000);
    let html = format!(r#"<html><head><meta property="og:title" content="Real">{flood}</head></html>"#);
    assert_eq!(read_meta(&Page::parse(&html))["author"].len(), MAX_PER_KEY);
    assert_eq!(parse_webpage(&html, "https://x.example/").title, "Real");
}

/// What an HTML parser is slowest at, after a title. Most of these take minutes, or all the memory,
/// when they are parsed whole.
#[test]
fn pages_made_to_stall_a_parser_are_read_from_their_start() {
    let formatting: String = (0..2000).map(|i| format!("<b id={i}>")).collect();
    let hostile = [
        "<div>".repeat(2_000_000),
        "<svg><g>".repeat(800_000),
        format!("{formatting}{}", "<p>x".repeat(1_500_000)),
        "<a href=1><table>".repeat(400_000),
        "<!--<script><div>".repeat(400_000),
        format!("<div {}>", (0..200_000).map(|i| format!("a{i}=1 ")).collect::<String>()),
        "<p>".repeat(2_700_000),
        "\u{e9}".repeat(25 << 20),
    ];
    for body in hostile {
        let r = parse_webpage(&format!("<title>Real</title>{body}"), "https://x.example/");
        assert_eq!(r.title, "Real", "{:.40}", body);
    }
}

#[test]
fn json_ld_nested_without_end_is_ignored() {
    let deep = |open: &str, close: &str| with_ld(&(open.repeat(200_000) + "1" + &close.repeat(200_000)));
    let html = deep("[", "]") + &deep(r#"{"@graph":"#, "}") + &with_ld(r#"{"@type":"Article","headline":"Real"}"#);
    assert_eq!(parse_webpage(&html, "https://x.example/").title, "Real");
}

#[test]
fn a_real_page_is_read_to_its_end() {
    let list = r#"<ul class="x"><li><p>One <b>two</b> <svg><path d="M0/"/><g><title>t</title></g></svg><br><input value=">"></li></ul>"#;
    let nav = r#"<nav><!-- <div> --><script>if (a < b) "<div><div>"</script><select><option>a<option>b</select></nav>"#;
    let html = format!(
        "<html><body>{}{}</body></html>",
        format!("{nav}{list}").repeat(3000),
        with_ld(r#"{"@type":"Article","headline":"Real"}"#)
    );
    assert_eq!(parse_webpage(&html, "https://x.example/").title, "Real");
}
