//! COinS, the descriptions that libraries put in their pages: the cases of the plugin's
//! `scholarly.test.ts`.

use library::metadata::{
    coins::{found_from_context_object, parse_context_object},
    webpage::parse_webpage,
};

/// `html` without what is from `start` to the next `end`.
fn without(html: &str, start: &str, end: &str) -> String {
    let at = html.find(start).unwrap();
    let after = at + html[at..].find(end).unwrap() + end.len();
    format!("{}{}", &html[..at], &html[after..])
}

#[test]
fn a_context_object_is_decoded_into_a_work() {
    let f = found_from_context_object(&parse_context_object(
        "ctx_ver=Z39.88-2004&rft_val_fmt=info%3Aofi%2Ffmt%3Akev%3Amtx%3Abook&rft.genre=bookitem&rft.atitle=A+Chapter&rft.btitle=The+Book&rft.aulast=Lovelace&rft.aufirst=Ada&rft.date=1843&rft.pub=Taylor&rft.place=London&rft.pages=1-20&rft.isbn=978-0-14-312837-3",
    ));
    assert_eq!((f.kind.as_deref(), f.title.as_deref()), (Some("chapter"), Some("A Chapter")));
    assert_eq!((f.journal.as_deref(), f.authors), (Some("The Book"), vec!["Ada Lovelace".to_string()]));
    assert_eq!((f.date.as_deref(), f.publisher.as_deref()), (Some("1843"), Some("Taylor")));
    assert_eq!((f.place.as_deref(), f.isbn.as_deref()), (Some("London"), Some("9780143128373")));
}

#[test]
fn the_only_coins_span_of_a_page_describes_it() {
    let r = parse_webpage(include_str!("fixtures/web/coins-article.html"), "https://repository.example.edu/item/42");
    assert_eq!(r.title, "Rivers of Memory: Oral History in the Mekong Delta");
    assert_eq!((r.kind.as_str(), r.date.as_deref()), ("article", Some("2019-06")));
    assert_eq!(r.authors, ["Thi Lan Nguyen", "Paul Okafor"]);
    assert_eq!(r.journal.as_deref(), Some("Journal of Southeast Asian Studies"));
    assert_eq!((r.volume.as_deref(), r.issue.as_deref(), r.pages.as_deref()), (Some("50"), Some("2"), Some("211-234")));
    assert_eq!((r.issn.as_deref(), r.doi.as_deref()), (Some("0022-4634"), Some("10.1017/S0022463419000123")));
    assert_eq!(r.abstract_text.as_deref(), Some("How villagers remember the floods."));
    assert!(r.source.contains("COinS"));
}

#[test]
fn coins_of_cited_works_are_not_taken_for_the_page() {
    let (page, url) = (include_str!("fixtures/web/coins-cited.html"), "https://encyclopedia.example/Mekong_Delta");
    let r = parse_webpage(page, url);
    assert_eq!((r.title.as_str(), r.authors), ("Mekong Delta - Encyclopedia", vec![]));
    assert_eq!((r.doi, r.isbn), (None, None));
    // Nor is a single span about another work.
    assert_eq!(parse_webpage(&without(page, "<li>Smith", "</li>"), url).doi, None);
}

#[test]
fn coins_cannot_give_a_script_as_the_address() {
    let html = r#"<title>T Title Here</title><span class="Z3988" title="rft.atitle=T+Title+Here&rft_id=javascript%3Aalert(1)&rft.identifier=javascript%3Aalert(1)"></span>"#;
    assert_eq!(parse_webpage(html, "https://example.com/t").url.as_deref(), Some("https://example.com/t"));
}
