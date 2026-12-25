//! What the data and the bylines of a page say: the cases of the plugin's `web.test.ts` on news sites,
//! blogs and videos.

use library::metadata::{types::ReferenceData, webpage::parse_webpage};

fn abstract_of(r: &ReferenceData) -> &str {
    r.abstract_text.as_deref().unwrap_or_default()
}

/// A page whose JSON-LD is this.
fn with_ld(json: &str) -> String {
    format!(r#"<script type="application/ld+json">{json}</script>"#)
}

#[test]
fn json_ld_articles_in_a_graph_with_several_authors() {
    let html = with_ld(
        r#"{"@context":"https://schema.org","@graph":[
		{"@type":"WebSite","name":"Example"},
		{"@type":["NewsArticle"],"headline":"Rivers &amp; Roads","datePublished":"2024-02-29T08:00:00-05:00",
		 "author":[{"@type":"Person","name":"Ana Lima"},{"@type":"Person","name":"Bo Chen"}],
		 "publisher":{"@type":"Organization","name":"Example News"},"description":"A story."}]}"#,
    );
    let r = parse_webpage(&html, "https://news.example/a");
    assert_eq!((r.title.as_str(), r.date.as_deref()), ("Rivers & Roads", Some("2024-02-29")));
    assert_eq!(r.authors, ["Ana Lima", "Bo Chen"]);
    assert_eq!((r.publisher.as_deref(), abstract_of(&r)), (Some("Example News"), "A story."));
}

#[test]
fn broken_or_hostile_json_ld_is_ignored() {
    let html = with_ld("{nope")
        + &with_ld(r#"{"@type":"Article","name":{"x":1},"author":42,"datePublished":["x"]}"#)
        + r#"<meta property="og:title" content="Fallback">"#;
    let r = parse_webpage(&html, "https://example.com/");
    assert_eq!((r.title.as_str(), r.authors, r.date), ("Fallback", vec![], None));
}

#[test]
fn json_ld_with_half_an_emoji_is_read() {
    let r =
        parse_webpage(&with_ld(r#"{"@type":"Article","headline":"Tea \\u \ud83c\udf75 \ud83c"}"#), "https://e.com/");
    assert_eq!(r.title, "Tea \\u \u{1f375} \u{fffd}");
}

#[test]
fn a_truncated_description_gives_way_to_a_full_one() {
    let html = r#"<meta name="citation_abstract" content="Short and cut off no longer, this is the whole thing.">"#
        .to_string()
        + &with_ld(r#"{"@type":"Article","headline":"H","description":"Short and cut…"}"#);
    let r = parse_webpage(&html, "https://example.com/");
    assert_eq!(abstract_of(&r), "Short and cut off no longer, this is the whole thing.");
}

#[test]
fn a_product_barcode_is_not_taken_for_an_isbn() {
    let r = parse_webpage(
        &with_ld(r#"{"@type":"CreativeWork","name":"Pens","gtin13":"4006381333931"}"#),
        "https://shop.example/pens",
    );
    assert_eq!((r.isbn, r.kind.as_str()), (None, "webpage"));
}

#[test]
fn a_book_edition_supplies_its_isbn_and_date() {
    let html = with_ld(
        r#"{"@type":"Book","name":"W","author":"A Writer","workExample":[{"@type":"Book","isbn":"978-0-593-13520-4","datePublished":"2021-05-04"}]}"#,
    );
    let r = parse_webpage(&html, "https://books.example/w");
    assert_eq!((r.isbn.as_deref(), r.date.as_deref()), (Some("9780593135204"), Some("2021-05-04")));
    assert_eq!(r.authors, ["A Writer"]);
}

#[test]
fn an_author_given_as_a_reference_is_resolved() {
    let html = with_ld(
        r#"{"@graph":[
		{"@type":"NewsArticle","headline":"Chip","datePublished":"2023-07-21","author":{"@id":"https://n.example/author/lee/#author"}},
		{"@type":"Person","@id":"https://n.example/author/lee/#author","name":"Lee Brand"}]}"#,
    );
    assert_eq!(parse_webpage(&html, "https://n.example/a").authors, ["Lee Brand"]);
}

#[test]
fn a_block_naming_its_authors_beats_the_account_that_posted() {
    let html = with_ld(
        r##"{"@graph":[
		{"@type":"Article","headline":"Twelve New Ways","author":{"name":"CMS Admin","@id":"#/schema/person/1"},"datePublished":"2024-01-24"},
		{"@type":"Person","@id":"#/schema/person/1","name":"CMS Admin"}]}"##,
    ) + &with_ld(
        r#"{"@type":"NewsArticle","headline":"Twelve New Ways","author":[{"@type":"Person","name":"Jay Carver"}],"datePublished":"2024-01-24"}"#,
    );
    assert_eq!(parse_webpage(&html, "https://ct.example/a").authors, ["Jay Carver"]);
}

#[test]
fn a_web_page_item_still_gives_its_date_and_rel_author_the_byline() {
    let html = with_ld(
        r#"{"@graph":[{"@type":"WebPage","name":"A king meets a king","datePublished":"2023-05-25T04:00:27+00:00"},{"@type":"WebSite","name":"News"}]}"#,
    ) + r#"<div class="meta"><span class="meta-author vcard author"><a href="/author/kate" rel="author">Kate Hart</a></span></div><article><p>Text</p></article>"#;
    let r = parse_webpage(&html, "https://news.example/a");
    assert_eq!((r.date.as_deref(), r.authors), (Some("2023-05-25"), vec!["Kate Hart".to_string()]));
}

#[test]
fn a_page_that_is_only_a_web_page_item_takes_its_kind_from_og_type() {
    let html = r#"<meta property="og:type" content="article">"#.to_string()
        + &with_ld(r#"{"@type":"WebPage","name":"A king","datePublished":"2023-05-25"}"#);
    let r = parse_webpage(&html, "https://news.example/a");
    assert_eq!((r.kind.as_str(), r.date.as_deref()), ("article", Some("2023-05-25")));
}

#[test]
fn youtube_channel_comes_from_microdata() {
    let html = r#"<meta itemprop="datePublished" content="2013-02-25"><span itemprop="author" itemscope itemtype="http://schema.org/Person"><link itemprop="url" href="http://www.youtube.com/@TED"><link itemprop="name" content="TED"></span>"#;
    let r = parse_webpage(html, "https://www.youtube.com/watch?v=x");
    assert_eq!((r.authors, r.date.as_deref()), (vec!["TED".to_string()], Some("2013-02-25")));
    assert_eq!(r.kind, "video");
}

#[test]
fn author_and_byline_links_are_read_inside_the_article_if_they_look_like_names() {
    let blog = r#"<article><a href="/author/joao-silva/">João Silva</a></article><aside><a href="/author/someone-else/">Someone Else</a></aside>"#;
    assert_eq!(parse_webpage(blog, "https://blog.example/p").authors, ["João Silva"]);
    let magazine = r#"<p class="byline"><span class="x_byline">by <a href="/search?term=Ann B. Marsh">Ann B. Marsh</a> and <a href="/search?term=Roy W. Lund">Roy W. Lund</a> <a href="/follow">follow this topic</a></span></p>"#;
    assert_eq!(parse_webpage(magazine, "https://mag.example/p").authors, ["Ann B. Marsh", "Roy W. Lund"]);
}

#[test]
fn a_picture_shown_without_scripts_is_not_part_of_a_name() {
    let html = r#"<a rel="author" href="/a"><noscript><img src="/face.jpg"></noscript>Jane Doe</a>"#;
    assert_eq!(parse_webpage(html, "https://blog.example/p").authors, ["Jane Doe"]);
}

#[test]
fn the_time_element_of_an_article_is_the_date_of_last_resort() {
    let html = r#"<meta name="author" content="Eric Stone"><article><time datetime="2023-05-29T05:40">29 May, 2023 05:40 BST</time></article><footer><time datetime="2020-01-01">old</time></footer>"#;
    assert_eq!(parse_webpage(html, "https://news.example/a").date.as_deref(), Some("2023-05-29"));
    let tagged = format!(r#"<meta property="article:published_time" content="2021-01-02">{html}"#);
    assert_eq!(parse_webpage(&tagged, "https://news.example/a").date.as_deref(), Some("2021-01-02"), "tags win");
}

#[test]
fn news_and_blog_posts_are_articles_and_other_pages_stay_webpages() {
    let kind = |html: &str| parse_webpage(html, "https://n.example/a").kind;
    let ld = |kind: &str| with_ld(&format!(r#"{{"@type":"{kind}","headline":"H"}}"#));
    for article in ["NewsArticle", "BlogPosting", "Article", "ReportageNewsArticle"] {
        assert_eq!(kind(&ld(article)), "article", "{article}");
    }
    assert_eq!(kind(r#"<meta property="og:type" content="article"><title>T</title>"#), "article");
    assert_eq!(kind(r#"<meta property="og:type" content="website"><title>T</title>"#), "webpage");
    assert_eq!(kind(&ld("WebPage")), "webpage");
}

#[test]
fn a_linked_graph_is_resolved_by_id_and_its_cycles_do_not_loop() {
    let html = with_ld(
        r##"{"@context":"https://schema.org","@graph":[
		{"@type":"Article","@id":"#article","headline":"Linked","author":{"@id":"#author"},"publisher":{"@id":"#publisher"},"isPartOf":{"@id":"#website"},"datePublished":"2022-02-02"},
		{"@type":"Person","@id":"#author","name":"Ana Lima","author":{"@id":"#author"}},
		{"@type":"Organization","@id":"#publisher","name":"Example Media"},
		{"@type":"WebSite","@id":"#website","name":"Example Site","isPartOf":{"@id":"#article"}}]}"##,
    );
    let r = parse_webpage(&html, "https://y.example/a");
    assert_eq!(r.authors, ["Ana Lima"]);
    assert_eq!((r.publisher.as_deref(), r.journal.as_deref()), (Some("Example Media"), Some("Example Site")));
}

#[test]
fn the_source_names_the_layers_that_supplied_metadata() {
    let html = with_ld(r#"{"@type":"Article","headline":"H"}"#) + r#"<meta name="author" content="Ana Lima">"#;
    assert_eq!(parse_webpage(&html, "https://example.com/h").source, "page web (schema.org, balises meta)");
    assert_eq!(parse_webpage("", "https://example.com/h").source, "page web");
}
