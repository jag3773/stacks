//! Book shops and GitHub, whose pages are read by their own layout: the cases of the plugin's `web.test.ts`.

use library::metadata::{github::parse_github_repo, types::ReferenceData, webpage::parse_webpage};

/// The four things every source should come back with.
fn assert_core(r: &ReferenceData, title: &str, author: &str, date: &str) {
    assert_eq!((r.title.as_str(), r.authors.clone()), (title, vec![author.to_string()]));
    assert_eq!((r.date.as_deref(), r.year), (Some(date), date[..4].parse().ok()));
    assert!(r.abstract_text.is_some());
}

fn abstract_of(r: &ReferenceData) -> &str {
    r.abstract_text.as_deref().unwrap_or_default()
}

/// A page whose JSON-LD is this.
fn with_ld(json: &str) -> String {
    format!(r#"<script type="application/ld+json">{json}</script>"#)
}

/// `html` without what is from `start` to the next `end`.
fn without(html: &str, start: &str, end: &str) -> String {
    let at = html.find(start).unwrap();
    let after = at + html[at..].find(end).unwrap() + end.len();
    format!("{}{}", &html[..at], &html[after..])
}

#[test]
fn amazon_book_page() {
    let r = parse_webpage(include_str!("fixtures/web/amazon-book.html"), "https://www.amazon.com/dp/0593135202");
    assert_core(&r, "Project Hail Mary: A Novel", "Andy Weir", "2021-05-04");
    assert!(abstract_of(&r).starts_with("#1 NEW YORK TIMES BESTSELLER "));
    assert!(abstract_of(&r).contains("A lone astronaut must save the earth"));
    assert_eq!((r.kind.as_str(), r.isbn.as_deref()), ("book", Some("9780593135204")));
    assert_eq!((r.publisher.as_deref(), r.family_names), (Some("Ballantine Books"), vec!["Weir".to_string()]));
}

#[test]
fn goodreads_book_page_gives_the_full_description_and_date_from_its_data() {
    let url = "https://www.goodreads.com/book/show/54493401-project-hail-mary";
    let r = parse_webpage(include_str!("fixtures/web/goodreads-book.html"), url);
    assert_core(&r, "Project Hail Mary", "Andy Weir", "2021-05-04");
    assert!(abstract_of(&r).starts_with("Ryland Grace is the sole survivor"));
    assert!(abstract_of(&r).ends_with("\n\nOr does he?"));
    assert_eq!((r.kind.as_str(), r.isbn.as_deref()), ("book", Some("9780593135204")));
    assert_eq!((r.publisher.as_deref(), r.url.as_deref()), (Some("Ballantine Books"), Some(url)));
}

#[test]
fn goodreads_date_comes_from_its_data_when_the_visible_line_is_missing() {
    let page = include_str!("fixtures/web/goodreads-book.html");
    let at = page.find(r#"data-testid="publicationInfo""#).unwrap();
    let start = page[..at].rfind('<').unwrap();
    let html = format!("{}{}", &page[..start], without(&page[start..], "<", "</"));
    assert!(!html.contains("publicationInfo"));
    let r = parse_webpage(&html, "https://www.goodreads.com/book/show/54493401");
    assert_eq!(r.date.as_deref(), Some("2021-05-04"));
}

#[test]
fn kobo_book_page() {
    let page = include_str!("fixtures/web/kobo-book.html");
    let url = "https://www.kobo.com/us/en/ebook/project-hail-mary";
    let r = parse_webpage(page, url);
    assert_core(&r, "Project Hail Mary", "Andy Weir", "2021-05-04");
    assert!(abstract_of(&r).starts_with("THE SUNDAY TIMES BESTSELLING NOVEL\n\n"));
    assert!(abstract_of(&r).contains("A lone astronaut.") && !abstract_of(&r).contains("Rakuten Kobo"));
    assert_eq!((r.kind.as_str(), r.isbn.as_deref()), ("book", Some("9781473582583")));
    assert_eq!(r.publisher.as_deref(), Some("Random House"));
    // Without its synopsis, the JSON-LD description loses the advertisement in front.
    let r = parse_webpage(&without(page, r#"<div class="synopsis-description""#, "</div>"), url);
    assert!(abstract_of(&r).starts_with("THE SUNDAY TIMES BESTSELLING NOVEL"), "{}", abstract_of(&r));
}

#[test]
fn github_repository_from_the_api() {
    let json = |s: &str| serde_json::from_str(s).unwrap();
    let r = parse_github_repo(
        &json(include_str!("fixtures/web/github-repo.json")),
        Some(&json(include_str!("fixtures/web/github-user.json"))),
    )
    .unwrap();
    assert_core(&r, "obsidian-library", "Ada Lovelace", "2026-11-08");
    assert_eq!(abstract_of(&r), "A full featured library plugin for Obsidian");
    assert_eq!((r.kind.as_str(), r.journal.as_deref()), ("software", Some("GitHub")));
    assert_eq!(r.url.as_deref(), Some("https://github.com/example-user/obsidian-library"));
    assert_eq!(r.family_names, ["Lovelace"]);
}

#[test]
fn github_repository_page_without_the_api() {
    let r = parse_webpage(
        include_str!("fixtures/web/github-repo.html"),
        "https://github.com/example-user/obsidian-library",
    );
    assert_eq!((r.title.as_str(), r.kind.as_str()), ("obsidian-library", "software"));
    assert_eq!(r.authors, ["example-user"]);
    assert_eq!(abstract_of(&r), "A full featured library plugin for Obsidian");
}

#[test]
fn amazon_sorts_its_byline_by_role() {
    let person = |name: &str, role: &str| {
        format!(
            r##"<span class="author"><a class="a-link-normal" href="#">{name}</a><span class="contribution"><span>({role})</span></span></span>"##
        )
    };
    let people = person("Jorge Luis Borges", "Author")
        + &person("Andrew Hurley", "Translator")
        + &person("Ana Reader", "Narrator");
    let html = format!(r#"<span id="productTitle">Ficciones</span><div id="bylineInfo">{people}</div>"#);
    let r = parse_webpage(&html, "https://www.amazon.com/dp/x");
    assert_eq!((r.authors, r.translators), (vec!["Jorge Luis Borges".to_string()], vec!["Andrew Hurley".to_string()]));
    assert_eq!(r.contributors, ["Ana Reader"]);
    let edited = parse_webpage(&html.replace("(Author)", "(Editor)"), "https://www.amazon.com/dp/x");
    assert_eq!((edited.authors, edited.editors), (vec![], vec!["Jorge Luis Borges".to_string()]));
    assert_eq!(edited.family_names, ["Borges"], "an edited book's citekey uses its editor");
}

const TRANSLATOR_ONLY: &str = r##"<span id="productTitle">Ficciones</span><div id="bylineInfo"><span class="author"><a class="a-link-normal" href="#">Ana Translator</a><span class="contribution">(Translator)</span></span></div>"##;

#[test]
fn an_amazon_byline_with_only_a_translator_does_not_beat_the_real_author() {
    let html = TRANSLATOR_ONLY.to_string()
        + &with_ld(r#"{"@type":"Book","name":"Ficciones","author":{"name":"Real Author"}}"#);
    assert_eq!(parse_webpage(&html, "https://www.amazon.com/dp/x").authors, ["Real Author"]);
    let alone = parse_webpage(TRANSLATOR_ONLY, "https://www.amazon.com/dp/x");
    assert_eq!((alone.authors, alone.translators), (vec![], vec!["Ana Translator".to_string()]));
}
