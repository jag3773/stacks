//! Finer points of the citations: numbers, initials, order, languages, and what must not break. The
//! expected texts are what the plugin's processor writes for the same records, unless a comment says why not.

mod notes;

use library::{
    citation::CslItem,
    csl::{Cite, CslError, CslProcessor},
};
use notes::item;
use serde_json::{Value, json};

const NUMERIC: &str = include_str!("fixtures/csl/numeric.csl");

fn chicago() -> CslProcessor {
    CslProcessor::bundled().unwrap()
}

/// A book by the authors, with other properties.
fn book(key: &str, authors: &[&str], more: Value) -> CslItem {
    let mut properties = json!({"citekey": key, "type": "book", "authors": authors, "publisher": "P"});
    properties.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    item(properties)
}

fn entries(items: &[CslItem]) -> Vec<String> {
    chicago().bibliography(items).unwrap().text.lines().map(str::to_string).collect()
}

fn cite(item: &CslItem, locator: &str) -> String {
    let cite = Cite { locator: Some(locator.into()), ..Cite::new(&item.id) };
    chicago().citation(std::slice::from_ref(item), &[cite]).unwrap().text
}

/// A style that prints one thing.
fn style(macros: &str, layout: &str) -> Result<CslProcessor, CslError> {
    let xml = format!(
        "<style xmlns=\"http://purl.org/net/xbiblio/csl\" class=\"in-text\" version=\"1.0\"><info><title>T</title>\
         <id>t</id><updated>2020-01-01T00:00:00+00:00</updated></info>{macros}\
         <citation><layout>{layout}</layout></citation></style>"
    );
    CslProcessor::new(&xml, &[], None)
}

#[test]
fn volumes_have_one_label_whatever_the_note_says() {
    let with = |volume: &str| entries(&[book("a", &["Ana Lima"], json!({"title": "T", "volume": volume}))]).remove(0);
    assert_eq!(with("2"), "Lima, Ana. n.d. T. Vol. 2. P.");
    assert_eq!(with("vol. 2"), "Lima, Ana. n.d. T. Vol. 2. P.");
    assert_eq!(with("12A"), "Lima, Ana. n.d. T. Vol. 12A. P.");
    assert_eq!(with("3-4"), "Lima, Ana. n.d. T. Vols. 3–4. P.");
}

#[test]
fn page_ranges_are_shortened_as_the_style_asks() {
    let one = book("a", &["Ana Lima"], json!({"title": "T", "year": 2001}));
    assert_eq!(cite(&one, "103-105"), "(Lima 2001, 103–5)");
    assert_eq!(cite(&one, "4, 6-8"), "(Lima 2001, 4, 6–8)");
    assert_eq!(cite(&one, "ii-iv"), "(Lima 2001, ii–iv)");
    assert_eq!(cite(&one, "chap. 103-105"), "(Lima 2001, chaps. 103–105)");
    assert_eq!(cite(&one, "12f."), "(Lima 2001, 12f.)");
}

#[test]
fn initials_and_particles_are_where_the_style_puts_them() {
    let items = [
        book("t", &["J.R.R. Tolkien"], json!({"title": "A", "year": 1954})),
        book("s", &["de Silva, Ana"], json!({"title": "B", "year": 2001})),
    ];
    assert_eq!(entries(&items), ["Silva, Ana de. 2001. B. P.", "Tolkien, J. R. R. 1954. A. P."]);
    assert_eq!(cite(&items[1], "3"), "(de Silva 2001, 3)");
}

#[test]
fn two_authors_of_one_family_name_are_told_apart() {
    let items = [
        book("a", &["Ana Lima"], json!({"title": "A", "year": 2001})),
        book("b", &["Bo Lima"], json!({"title": "B", "year": 2005})),
    ];
    let cites = [Cite::new("a"), Cite::new("b")];
    assert_eq!(chicago().citation(&items, &cites).unwrap().text, "(A. Lima 2001; B. Lima 2005)");
}

#[test]
fn entries_without_an_author_are_sorted_by_their_title_and_those_without_a_date_come_last() {
    let items = [
        book("d", &["Ana Lima"], json!({"title": "Undated"})),
        book("c", &["Ana Lima"], json!({"title": "Zebra", "year": 2001})),
        book("b", &[], json!({"title": "Maps", "year": 2001})),
        book("a", &["Ana Lima"], json!({"title": "Ape", "year": 2001})),
    ];
    let expected =
        ["Lima, Ana. 2001a. Ape. P.", "Lima, Ana. 2001b. Zebra. P.", "Lima, Ana. n.d. Undated. P.", "Maps. 2001. P."];
    assert_eq!(entries(&items), expected);
}

#[test]
fn letters_after_the_year_follow_the_bibliography_and_do_not_stop_at_z() {
    let items: Vec<CslItem> = (0..28)
        .map(|i| book(&format!("k{i}"), &["Ana Lima"], json!({"title": format!("Part {:02}", 27 - i), "year": 2001})))
        .collect();
    let entries = entries(&items);
    assert_eq!(entries[0], "Lima, Ana. 2001a. Part 00. P.");
    // The plugin goes on with "aa" too.
    assert_eq!(entries[27], "Lima, Ana. 2001ab. Part 27. P.");
    let last = chicago().citation(&items, &[Cite::new("k0"), Cite::new("k27")]).unwrap().text;
    assert_eq!(last, "(Lima 2001ab, 2001a)");
    let undated = [
        book("x", &["Ana Lima", "Bo Roy"], json!({"title": "A"})),
        book("y", &["Ana Lima", "Bo Roy"], json!({"title": "B"})),
    ];
    let cites = [Cite::new("x"), Cite::new("y")];
    assert_eq!(chicago().citation(&undated, &cites).unwrap().text, "(Lima and Roy, n.d.-a, n.d.-b)");
}

#[test]
fn a_locale_changes_the_words_the_quotation_marks_and_the_case_of_titles() {
    // The US English file, with the words of the test in French: a locale has every term, or a style that asks
    // for one it lacks fails, as in the plugin.
    let words = [
        ("xml:lang=\"en-US\"", "xml:lang=\"fr-FR\""),
        ("punctuation-in-quote=\"true\"", "punctuation-in-quote=\"false\""),
        ("<term name=\"open-quote\">“<", "<term name=\"open-quote\">« <"),
        ("<term name=\"close-quote\">”<", "<term name=\"close-quote\"> »<"),
        ("<term name=\"and\">and<", "<term name=\"and\">et<"),
        ("<term name=\"no date\" form=\"short\">n.d.<", "<term name=\"no date\" form=\"short\">s. d.<"),
        ("<term name=\"in\">in<", "<term name=\"in\">dans<"),
    ];
    let french = words.iter().fold(library::csl::BUNDLED_LOCALE.to_string(), |xml, (english, french)| {
        assert!(xml.contains(english), "{english}");
        xml.replace(english, french)
    });
    let p = CslProcessor::new(library::csl::BUNDLED_STYLE, &[&french], None).unwrap();
    let chapter = item(json!({
        "citekey": "a", "type": "chapter", "title": "On it", "authors": ["Ana Lima", "Luc Roy"], "journal": "Atlas",
        "publisher": "P",
    }));
    let text = p.bibliography(&[chapter]).unwrap().text;
    assert_eq!(text, "Lima, Ana, et Luc Roy. s. d. « On it ». Dans Atlas. P.");
}

#[test]
fn a_style_whose_parts_never_end_is_refused() {
    let endless = |macros: &str, layout: &str| matches!(style(macros, layout), Err(CslError::NotAStyle(_)));
    assert!(endless("<macro name=\"a\"><text macro=\"a\"/></macro>", "<text macro=\"a\"/>"));
    let around = "<macro name=\"a\"><text macro=\"b\"/></macro><macro name=\"b\"><text macro=\"a\"/></macro>";
    assert!(endless(around, "<text macro=\"a\"/>"));
    let deep = format!("{}<text variable=\"title\"/>{}", "<group>".repeat(50_000), "</group>".repeat(50_000));
    assert!(endless("", &deep));
    // Each macro twice in the next one: a billion of them for thirty lines.
    let doubled: String = (1..40)
        .map(|i| format!("<macro name=\"m{i}\"><text macro=\"m{0}\"/><text macro=\"m{0}\"/></macro>", i - 1))
        .collect();
    let bomb = format!("<macro name=\"m0\"><text variable=\"title\"/></macro>{doubled}");
    assert!(endless(&bomb, "<text macro=\"m39\"/>"));
}

#[test]
fn records_no_style_expects_are_formatted_without_stopping_the_program() {
    let odd: Vec<CslItem> = [
        json!({"id": "a", "type": "book", "issued": {"date-parts": [[2020, 13, 45]]}, "title": "\u{f0001}x\u{100001}"}),
        json!({"id": "a", "type": "", "issued": {"date-parts": [[]]}, "author": [{}]}),
        json!({"id": "", "type": "book", "issued": {"date-parts": [[-500, 1, 1]]}, "author": [{"given": "Ana"}]}),
        json!({"id": "d", "type": "chapter", "issued": {"date-parts": [[i32::MIN]]}, "page": "–", "volume": "1,,2"}),
    ]
    .into_iter()
    .map(|record| serde_json::from_value(record).unwrap())
    .collect();
    for p in [chicago(), CslProcessor::new(NUMERIC, &[], None).unwrap()] {
        let cites: Vec<Cite> = odd.iter().map(|record| Cite::new(&record.id)).collect();
        assert!(p.citation(&odd, &cites).is_ok());
        let text = p.bibliography(&odd).unwrap().text;
        assert_eq!(text.lines().count(), 3, "{text}");
    }
}
