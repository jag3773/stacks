//! Note bodies and file names, ported from the template cases of the plugin's `identifiers.test.ts`.

use library::{
    js::decode_uri_component,
    template::{
        MAX_FILENAME_BYTES, TemplateValues, escape_markdown, markdown_safe_url, render_template, safe_filename,
    },
};
use url::Url;

fn values<'a>(pairs: &[(&'a str, &str)]) -> TemplateValues<'a> {
    pairs.iter().map(|(k, v)| (*k, (*v).into())).collect()
}

#[test]
fn template_sections_render_only_with_values() {
    let t = "# {{title}}\n{{#abstract}}## Abstract\n{{abstract}}\n{{/abstract}}## Annotations\n";
    assert_eq!(render_template(t, &values(&[("title", "X")])), "# X\n## Annotations\n");
    assert_eq!(
        render_template(t, &values(&[("title", "X"), ("abstract", "Y")])),
        "# X\n## Abstract\nY\n## Annotations\n"
    );
}

#[test]
fn a_section_left_open_stays_and_lists_join() {
    let mut v = values(&[("a", "1")]);
    v.insert("names", vec!["Ada".to_string(), "Bo".into()].into());
    assert_eq!(render_template("{{#a}}{{a}} {{names}} {{none}}|{{/b}}", &v), "{{#a}}1 Ada, Bo |{{/b}}");
    assert_eq!(render_template("{{{#a}}x{{#b}}y{{/a}}{{/b}}", &v), "{x{{#b}}y{{/b}}");
}

#[test]
fn safe_filenames() {
    assert_eq!(safe_filename("a: b/c?"), "a b c");
}

#[test]
fn safe_filenames_drop_leading_trailing_dots_and_control_characters() {
    assert_eq!(safe_filename("..hidden"), "hidden");
    assert_eq!(safe_filename("name. "), "name");
    assert_eq!(safe_filename("a\u{0}b"), "a b");
}

#[test]
fn escape_markdown_neutralises_remote_markup() {
    assert_eq!(
        escape_markdown("`$= dv.x` ![x](http://t/p.png) <img> #tag"),
        "\\`\\$= dv.x\\` \\!\\[x\\](http://t/p.png) \\<img\\> \\#tag"
    );
    assert_eq!(escape_markdown("a\nb"), "a b");
    assert_eq!(escape_markdown("a\r\nb\rc"), "a b\rc");
}

#[test]
fn safe_filenames_are_bounded_by_encoded_length_and_avoid_windows_device_names() {
    assert_eq!(safe_filename(&"😀".repeat(180)), "😀".repeat(MAX_FILENAME_BYTES / 4));
    assert!(safe_filename(&"é".repeat(300)).len() <= MAX_FILENAME_BYTES);
    assert_eq!(safe_filename("CON"), "CON_");
    assert_eq!(safe_filename("nul.tar"), "nul_.tar");
    assert_eq!(safe_filename("Console"), "Console");
}

#[test]
#[allow(clippy::disallowed_methods)] // a folder of its own, outside any vault
fn long_non_ascii_filenames_can_actually_be_written_with_a_collision_suffix() {
    let dir = std::env::temp_dir().join(format!("stacks-library-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for title in ["😀".repeat(180), "日本語のタイトル".repeat(40), "Ünïcödé ".repeat(60)] {
        let base = safe_filename(&title);
        assert!(!base.is_empty());
        std::fs::write(dir.join(format!("{base}.md")), "x").unwrap();
        std::fs::write(dir.join(format!("{base} 99.epub")), "x").unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn markdown_safe_url_encodes_markdown_syntax_but_keeps_the_destination() {
    let safe = |url| markdown_safe_url(url);
    assert_eq!(safe("https://evil.example/?a=`$=1+1`").as_deref(), Some("https://evil.example/?a=%60%24=1+1%60"));
    let breakout = safe("https://evil.example/)![](https://track.example/pixel)").unwrap();
    assert!(!breakout.contains(['(', ')', '[', ']', '!']), "{breakout}");
    let path = Url::parse(&breakout).unwrap().path().to_string();
    assert_eq!(decode_uri_component(&path).as_deref(), Some("/)![](https://track.example/pixel)"));
    assert_eq!(safe("https://example.com/a_b?q=%%x").as_deref(), Some("https://example.com/a%5Fb?q=%25%25x"));
    assert_eq!(safe("https://example.com/path?x=1#frag").as_deref(), Some("https://example.com/path?x=1#frag"));
    assert_eq!(safe("javascript:alert(1)"), None);
    assert_eq!(safe(""), None);
}

#[test]
fn templates_using_url_cant_be_broken_out_of() {
    let render = |template, url| {
        let url = markdown_safe_url(url).unwrap();
        render_template(template, &values(&[("url", &url)]))
    };
    let out = render("[Source]({{url}}) Source: {{url}}", "https://evil.example/)![](https://track.example/pixel)");
    assert!(!out.contains("![]"), "{out}");
    assert_eq!(out.matches(')').count(), 1);
    assert!(!render("Source: {{url}}", "https://e.example/?a=`$=1`").contains('`'));
}

#[test]
fn dotted_windows_device_names_get_a_safe_stem() {
    for (name, safe) in [
        ("NUL.tar", "NUL_.tar"),
        ("CON.example", "CON_.example"),
        ("COM1.paper", "COM1_.paper"),
        ("nul .tar.gz", "nul_.tar.gz"),
        ("Nullify.tar", "Nullify.tar"),
        ("aux", "aux_"),
    ] {
        assert_eq!(safe_filename(name), safe);
    }
}

#[test]
fn markdown_safe_url_keeps_ipv6_hosts_usable_and_rejects_odd_host_names() {
    let safe = |url| markdown_safe_url(url);
    let v6 = safe("https://[2606:4700:4700::1111]/reference").unwrap();
    assert_eq!(v6, "https://[2606:4700:4700::1111]/reference");
    assert_eq!(Url::parse(&v6).unwrap().host_str(), Some("[2606:4700:4700::1111]"));
    assert_eq!(safe("http://192.0.2.1:8080/a(b)").as_deref(), Some("http://192.0.2.1:8080/a%28b%29"));
    assert_eq!(safe("https://a`b.com/x"), None);
    assert_eq!(safe("https://a(b).com/"), None);
    assert_eq!(safe("https://user:pw@example.com/p").as_deref(), Some("https://example.com/p"));
    assert_eq!(safe("https://xn--bcher-kva.example/").as_deref(), Some("https://xn--bcher-kva.example/"));
}
