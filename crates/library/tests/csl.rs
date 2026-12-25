//! Citations and bibliographies formatted in a CSL style. The expected texts are what the plugin's processor
//! writes for the same records.

mod notes;

use library::{
    citation::CslItem,
    csl::{
        BUNDLED_STYLE, Cite, CslError, CslProcessor, Formatted, LocatorLabel, incomplete, locale_lang, split_locator,
        style_info,
    },
};
use logic::lang::in_english;
use notes::item;
use serde_json::json;

const NUMERIC: &str = include_str!("fixtures/csl/numeric.csl");
/// Invented records, with what the plugin writes for them: its own `src/csl.ts`, run under Node.
const PLUGIN: &str = include_str!("fixtures/csl/plugin.json");
const NOTE: &str = include_str!("fixtures/csl/note.csl");

fn porter() -> CslItem {
    item(json!({
        "citekey": "porterCreatingSharedValue2011", "type": "article", "title": "Creating Shared Value",
        "authors": ["[[Michael E. Porter]]", "[[Mark R. Kramer]]"], "published": "2011-01", "year": 2011,
        "journal": "Harvard Business Review", "volume": "89", "issue": "1/2", "pages": "62-77", "doi": "10.1000/hbr",
    }))
}

fn book() -> CslItem {
    item(json!({
        "citekey": "hookerLawsEcclesiasticalPolity1989", "type": "book",
        "title": "Of the Laws of Ecclesiastical Polity", "authors": ["[[Richard Hooker]]"], "year": 1989,
        "publisher": "Cambridge University Press", "place": "Cambridge",
    }))
}

fn chapter() -> CslItem {
    item(json!({
        "citekey": "limaMethod2020", "type": "chapter", "title": "On Method", "authors": ["Ana Lima"],
        "editors": ["[[Gabriel García Márquez|García Márquez, Gabriel]]"], "journal": "Collected Essays",
        "publisher": "Example Press", "place": "Chicago", "year": 2020, "pages": "10-25",
    }))
}

fn corporate() -> CslItem {
    item(json!({
        "citekey": "worldhealthorganizationWorldHealthStatistics2019", "type": "report",
        "title": "World Health Statistics", "authors": ["[[World Health Organization]]"], "publisher": "WHO",
        "place": "Geneva", "year": 2019,
    }))
}

fn undated() -> CslItem {
    item(json!({
        "citekey": "doeUndatedBook", "type": "book", "title": "Undated Book", "authors": ["Jane Doe"],
        "publisher": "Nowhere Press",
    }))
}

fn chicago() -> CslProcessor {
    CslProcessor::bundled().unwrap()
}

fn style(xml: &str) -> CslProcessor {
    CslProcessor::new(xml, &[], None).unwrap()
}

/// The citation of all the records, in their order.
fn cited(p: &CslProcessor, items: &[CslItem]) -> String {
    let cites: Vec<Cite> = items.iter().map(|i| Cite::new(&i.id)).collect();
    p.citation(items, &cites).unwrap().text
}

fn at(item: &CslItem, locator: &str) -> Cite {
    Cite { locator: Some(locator.into()), ..Cite::new(&item.id) }
}

/// A book that is only a title, an author and a year.
fn by(author: &str, title: &str, year: i32) -> CslItem {
    item(json!({
        "citekey": format!("{author}{title}{year}"), "type": "book", "title": title, "authors": [author], "year": year,
        "publisher": "P",
    }))
}

#[test]
fn the_text_is_the_one_the_plugin_writes() {
    let styles = [("chicago", chicago()), ("numeric", style(NUMERIC)), ("note", style(NOTE))];
    let cases: Vec<serde_json::Value> = serde_json::from_str(PLUGIN).unwrap();
    for case in cases {
        let p = &styles.iter().find(|(name, _)| case["style"] == *name).unwrap().1;
        let items: Vec<CslItem> = serde_json::from_value(case["items"].clone()).unwrap();
        let made = if case["mode"] == "bibliography" {
            p.bibliography(&items)
        } else {
            let read = |cite: &serde_json::Value| {
                let text = |name: &str| cite[name].as_str().map(str::to_string);
                Cite {
                    id: text("id").unwrap(),
                    locator: text("locator"),
                    prefix: text("prefix"),
                    suffix: text("suffix"),
                    suppress_author: cite["suppressAuthor"] == true,
                }
            };
            p.citation(&items, &case["cites"].as_array().unwrap().iter().map(read).collect::<Vec<_>>())
        };
        let made = made.unwrap();
        assert_eq!((json!(made.text), json!(made.html)), (case["text"].clone(), case["html"].clone()));
    }
}

#[test]
fn the_bundled_style_is_chicago_author_date_and_cites_in_the_text() {
    let info = style_info(BUNDLED_STYLE).unwrap();
    let title = info.title.unwrap();
    assert!(title.starts_with("Chicago Manual of Style") && title.contains("author-date"), "{title}");
    assert_eq!(info.class.as_deref(), Some("in-text"));
    assert!(!chicago().is_note());
}

#[test]
fn a_chicago_bibliography_has_a_book_an_article_a_chapter_an_organization_and_a_missing_date() {
    let bib = chicago().bibliography(&[porter(), book(), chapter(), corporate(), undated()]).unwrap();
    let expected = [
        "Doe, Jane. n.d. Undated Book. Nowhere Press.",
        "Hooker, Richard. 1989. Of the Laws of Ecclesiastical Polity. Cambridge University Press.",
        "Lima, Ana. 2020. “On Method.” In Collected Essays, edited by Gabriel García Márquez. Example Press.",
        "Porter, Michael E., and Mark R. Kramer. 2011. “Creating Shared Value.” Harvard Business Review 89 (1/2): \
         62–77. https://doi.org/10.1000/hbr.",
        "World Health Organization. 2019. World Health Statistics. WHO.",
    ];
    assert_eq!(bib.text, expected.join("\n"));
    assert!(bib.html.starts_with("<div class=\"csl-bib-body\">"));
    for part in [
        "<i>Of the Laws of Ecclesiastical Polity</i>",
        "In <i>Collected Essays</i>, edited by",
        "“Creating Shared Value.” <i>Harvard Business Review</i> 89",
    ] {
        assert!(bib.html.contains(part), "{part}\nis not in\n{}", bib.html);
    }
    let entries: Vec<&str> = bib.markdown.split("\n\n").collect();
    assert_eq!(
        entries[1],
        "Hooker, Richard. 1989. *Of the Laws of Ecclesiastical Polity*. Cambridge University Press."
    );
}

#[test]
fn chicago_cites_with_pages_and_several_sources() {
    let p = chicago();
    let one = p.citation(&[porter()], &[Cite::new(&porter().id)]).unwrap();
    let text = "(Porter and Kramer 2011)".to_string();
    assert_eq!(one, Formatted { html: text.clone(), text: text.clone(), markdown: text });
    assert_eq!(p.citation(&[porter()], &[at(&porter(), "p. 64")]).unwrap().text, "(Porter and Kramer 2011, 64)");
    assert_eq!(cited(&p, &[undated()]), "(Doe, n.d.)");
    assert_eq!(cited(&p, &[corporate(), book()]), "(World Health Organization 2019; Hooker 1989)");
    let bare = Cite { prefix: Some("see ".into()), suppress_author: true, ..at(&book(), "chap. 3") };
    assert_eq!(p.citation(&[book()], &[bare]).unwrap().text, "(see 1989, chap. 3)");
}

#[test]
fn works_of_one_author_and_year_are_told_apart_with_a_and_b() {
    let p = chicago();
    let books = [by("John Smith", "Alpha", 2001), by("John Smith", "Beta", 2001)];
    assert_eq!(p.bibliography(&books).unwrap().text, "Smith, John. 2001a. Alpha. P.\nSmith, John. 2001b. Beta. P.");
    assert_eq!(cited(&p, &books), "(Smith 2001a, 2001b)");
}

#[test]
fn an_author_cited_twice_among_others_is_named_again_only_after_them() {
    let p = chicago();
    let (alpha, beta) = (by("John Smith", "Alpha", 2001), by("John Smith", "Beta", 2005));
    assert_eq!(cited(&p, &[alpha.clone(), beta.clone(), book()]), "(Smith 2001, 2005; Hooker 1989)");
    assert_eq!(cited(&p, &[alpha.clone(), book(), beta.clone()]), "(Smith 2001; Hooker 1989; Smith 2005)");
    let items = [alpha.clone(), beta.clone(), book()];
    let cites =
        [at(&alpha, "12"), Cite { prefix: Some("but see".into()), ..Cite::new(&beta.id) }, Cite::new(&book().id)];
    assert_eq!(p.citation(&items, &cites).unwrap().text, "(Smith 2001, 12, but see 2005; Hooker 1989)");
}

#[test]
fn the_author_can_stand_in_the_sentence() {
    let p = chicago();
    assert_eq!(p.citation_in_text(&[book()], &[at(&book(), "12")]).unwrap().text, "Hooker (1989, 12)");
}

#[test]
fn a_source_that_is_not_among_the_records_is_left_out() {
    let p = chicago();
    let cites = [Cite::new("gone2001"), Cite::new(&book().id)];
    assert_eq!(p.citation(&[book()], &cites).unwrap().text, "(Hooker 1989)");
    assert_eq!(p.citation(&[], &[]).unwrap().text, "");
}

#[test]
fn an_edited_note_is_read_again() {
    let p = chicago();
    assert!(p.bibliography(&[book()]).unwrap().text.contains("Polity"));
    let after = CslItem { title: Some("A Different Title".into()), ..book() };
    let text = p.bibliography(&[after]).unwrap().text;
    assert!(text.contains("A Different Title") && !text.contains("Polity"));
}

#[test]
fn a_numeric_style_numbers_the_sources_in_the_order_given() {
    let p = style(NUMERIC);
    let bib = p.bibliography(&[porter(), book(), undated()]).unwrap();
    let expected = [
        "[1] M. E. Porter and M. R. Kramer, Creating Shared Value, 2011.",
        "[2] R. Hooker, Of the Laws of Ecclesiastical Polity, 1989.",
        "[3] J. Doe, Undated Book.",
    ];
    assert_eq!(bib.text, expected.join("\n"));
    assert_eq!(p.citation(&[porter()], &[at(&porter(), "12")]).unwrap().text, "[1, p. 12]");
}

#[test]
fn a_note_style_writes_the_text_of_a_footnote() {
    let p = style(NOTE);
    assert!(p.is_note());
    let cite = p.citation(&[book()], &[at(&book(), "45")]).unwrap();
    let text = "Richard Hooker, Of the Laws of Ecclesiastical Polity, Cambridge University Press, 1989, 45.";
    assert_eq!(cite.text, text);
    let html = "Richard Hooker, <i>Of the Laws of Ecclesiastical Polity</i>, Cambridge University Press, 1989, 45.";
    assert_eq!(cite.html, html);
    let bib = p.bibliography(&[undated(), book()]).unwrap().text;
    let expected = "Doe, Jane. Undated Book. Nowhere Press.\n\
                    Hooker, Richard. Of the Laws of Ecclesiastical Polity. Cambridge University Press.";
    assert_eq!(bib, expected);
}

#[test]
fn a_text_that_is_not_a_style_is_refused() {
    let refused = |xml: &str| CslProcessor::new(xml, &[], None).err().unwrap();
    assert!(in_english(|| refused("<locale/>").to_string()).contains("isn't a CSL style"));
    assert!(matches!(refused("<style class=\"note\">"), CslError::NotAStyle(_)));
    assert!(matches!(refused(""), CslError::NotAStyle(_)));
    let locale = CslProcessor::new(NOTE, &["<style/>"], None).err();
    assert!(matches!(locale, Some(CslError::NotALocale(_))));
}

#[test]
fn a_style_that_only_points_to_another_says_which() {
    let xml = r#"<style xmlns="http://purl.org/net/xbiblio/csl" version="1.0"><info><title>T</title><id>x</id>
        <link href="http://www.zotero.org/styles/apa" rel="independent-parent"/>
        <updated>2020-01-01T00:00:00+00:00</updated></info></style>"#;
    let error = CslProcessor::new(xml, &[], None).err();
    assert_eq!(error, Some(CslError::Dependent("http://www.zotero.org/styles/apa".into())));
}

#[test]
fn locators_say_what_they_count() {
    let read = |raw: &str| split_locator(raw).unwrap();
    let is = |label, text: &str| (label, text.to_string());
    assert_eq!(read("12"), is(LocatorLabel::Page, "12"));
    assert_eq!(read("pp. 12-14"), is(LocatorLabel::Page, "12-14"));
    assert_eq!(read("chap. 3"), is(LocatorLabel::Chapter, "3"));
    assert_eq!(read("§ 4"), is(LocatorLabel::Section, "4"));
    assert_eq!(split_locator("  "), None);
    // The plugin takes the "p" of these words for a page.
    assert_eq!(read("para. 5"), is(LocatorLabel::Paragraph, "5"));
    assert_eq!(read("pages 5"), is(LocatorLabel::Page, "5"));
    assert_eq!(read("chapter 3"), is(LocatorLabel::Chapter, "3"));
    assert_eq!(read("p12"), is(LocatorLabel::Page, "12"));
    assert_eq!(read("passim"), is(LocatorLabel::Page, "passim"));
}

#[test]
fn a_locale_file_is_known_by_its_language() {
    let xml = r#"<?xml version="1.0"?><locale xmlns="http://purl.org/net/xbiblio/csl" version="1.0" xml:lang="de-DE">"#;
    assert_eq!(locale_lang(xml).as_deref(), Some("de-DE"));
    assert_eq!(locale_lang("<style/>"), None);
}

#[test]
fn incomplete_records_are_listed_with_what_they_lack() {
    assert_eq!(in_english(|| incomplete(&[undated(), book()])), ["doeUndatedBook: issued"]);
}
