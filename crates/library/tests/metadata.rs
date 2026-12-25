//! What each service's answer gives. The cases of the plugin's `metadata.test.ts`, and of its
//! `scholarly.test.ts` on PubMed.

use library::{
    metadata::{
        arxiv::parse_arxiv,
        crossref::parse_csl,
        googlebooks::parse_google_books,
        openlibrary::parse_open_library,
        pubmed::{parse_pubmed, pubmed_date},
        webpage::parse_webpage,
    },
    names::PersonName,
};
use serde_json::json;

#[test]
fn open_library() {
    let answer = json!({ "ISBN:9780143128373": {
        "title": "The Brain's Way of Healing",
        "subtitle": "Remarkable Discoveries and Recoveries from the Frontiers of Neuroplasticity",
        "authors": [{ "name": "Norman Doidge" }],
        "publishers": [{ "name": "Penguin Books" }],
        "publish_places": [{ "name": "New York" }],
        "publish_date": "2016",
    }});
    let r = parse_open_library(&answer, "9780143128373").unwrap();
    assert_eq!(
        r.title,
        "The Brain's Way of Healing: Remarkable Discoveries and Recoveries from the Frontiers of Neuroplasticity"
    );
    assert_eq!((r.family_names, r.year), (vec!["Doidge".to_string()], Some(2016)));
    assert_eq!((r.publisher.as_deref(), r.place.as_deref()), (Some("Penguin Books"), Some("New York")));
    assert_eq!(parse_open_library(&answer, "9780143128374"), None);
}

#[test]
fn google_books() {
    let volume = json!({ "title": "Think Again", "authors": ["Adam Grant"], "publishedDate": "2021-02-02", "description": "<p>Hi</p>" });
    let r = parse_google_books(&json!({ "items": [{ "volumeInfo": volume }] }), "9781984878106").unwrap();
    assert_eq!((r.year, r.abstract_text.as_deref()), (Some(2021), Some("Hi")));
    assert_eq!(parse_google_books(&json!({ "totalItems": 0 }), "9781984878106"), None);
}

#[test]
fn crossref_csl() {
    let work = json!({
        "type": "journal-article",
        "title": ["Creating Shared Value"],
        "author": [{ "given": "Michael E.", "family": "Porter" }, { "given": "Mark R.", "family": "Kramer" }],
        "issued": { "date-parts": [[2011, 1]] },
        "container-title": ["Harvard Business Review"],
        "abstract": "<jats:p>Capitalism is under siege.</jats:p>",
        "DOI": "10.1000/hbr",
    });
    let r = parse_csl(&work, "10.1000/hbr", "Crossref").unwrap();
    assert_eq!(r.kind, "article");
    assert_eq!(r.authors, ["Michael E. Porter", "Mark R. Kramer"]);
    assert_eq!(r.family_names, ["Porter", "Kramer"]);
    assert_eq!(r.journal.as_deref(), Some("Harvard Business Review"));
    assert_eq!(r.abstract_text.as_deref(), Some("Capitalism is under siege."));
    assert_eq!((r.date.as_deref(), r.year), (Some("2011-01"), Some(2011)));
}

#[test]
fn csl_names_keep_their_parts_and_fields_their_first_value() {
    let work = json!({
        "type": "edited-book",
        "title": "A Reader",
        "container-title": "Not a journal",
        "editor": [
            { "given": "Ludwig", "non-dropping-particle": "van", "family": "Beethoven", "suffix": "Jr." },
            { "name": "World Health Organization" },
            { "given": "Nameless" },
        ],
        "volume": 3,
        "ISBN": "0-14-312837-X 978-0-14-312837-3",
        "ISSN": ["1234-5678", "8765-4321"],
        "issued": { "date-parts": [["1999"]] },
    });
    let r = parse_csl(&work, "10.1/x", "doi.org").unwrap();
    assert_eq!((r.kind.as_str(), r.journal), ("book", None));
    assert_eq!(r.editors, ["Ludwig van Beethoven Jr.", "World Health Organization"]);
    assert_eq!(r.family_names, ["Beethoven", "World Health Organization"], "an edited book is named by its editors");
    assert_eq!(r.names.editors[1], Some(PersonName::literal("World Health Organization")));
    assert_eq!((r.volume.as_deref(), r.isbn.as_deref()), (Some("3"), Some("014312837X")));
    assert_eq!((r.issn.as_deref(), r.year, r.doi.as_deref()), (Some("1234-5678"), Some(1999), Some("10.1/x")));
}

/// doi.org writes one text where Crossref writes a list.
#[test]
fn identifiers_are_read_from_a_text_and_from_a_list() {
    let read = |work, from| parse_csl(&work, "10.1/x", from).unwrap();
    let text = json!({ "type": "book", "title": "T", "ISSN": "1234-5678", "ISBN": "978-0-14-312837-3 014312837X" });
    let r = read(text, "doi.org");
    assert_eq!((r.issn.as_deref(), r.isbn.as_deref()), (Some("1234-5678"), Some("9780143128373")));
    let list = json!({ "title": ["T"], "ISSN": ["0017-8012", "1234-5678"], "ISBN": ["9780143128373"] });
    let r = read(list, "Crossref");
    assert_eq!((r.issn.as_deref(), r.isbn.as_deref()), (Some("0017-8012"), Some("9780143128373")));
}

#[test]
fn an_answer_of_another_shape_gives_nothing() {
    for odd in [json!(null), json!([]), json!("x"), json!({ "title": 5 }), json!({ "title": [] })] {
        assert_eq!(parse_csl(&odd, "10.1/x", "Crossref"), None);
        assert_eq!(parse_open_library(&odd, "1"), None);
        assert_eq!(parse_google_books(&json!({ "items": [{ "volumeInfo": odd }] }), "1"), None);
        assert_eq!(parse_pubmed(&json!({ "result": { "1": odd } }), "1"), None);
    }
    let odd = json!({ "title": "T", "author": 3, "issued": [], "ISBN": {}, "volume": [1], "abstract": 1 });
    assert_eq!(parse_csl(&odd, "10.1/x", "Crossref").unwrap().authors, Vec::<String>::new());
}

#[test]
fn arxiv_atom() {
    let xml = "<feed><entry><title>GPT-4 Technical\n\tReport</title><published>2023-03-15T17:15:04Z</published>\
        <summary>We report.</summary>\n\t<author><name>OpenAI</name></author></entry></feed>";
    let r = parse_arxiv(xml, "2303.08774").unwrap();
    assert_eq!((r.title.as_str(), r.year), ("GPT-4 Technical Report", Some(2023)));
    assert_eq!(r.url.as_deref(), Some("https://arxiv.org/abs/2303.08774"));
    assert_eq!(parse_arxiv("<feed><entry><title>Error</title></entry></feed>", "9999.99999"), None);
}

#[test]
fn arxiv_entities_are_decoded() {
    let xml = "<entry><title>Cats &amp; Dogs</title><author><name>A &amp; <i>B</i></name></author></entry>";
    let r = parse_arxiv(xml, "2301.00001").unwrap();
    assert_eq!((r.title.as_str(), r.authors), ("Cats & Dogs", vec!["A & B".to_string()]));
}

#[test]
fn web_page_meta_tags() {
    let html = r#"<html><head><title>Fallback</title>
	<meta property="og:title" content="On Silos">
	<meta name="author" content="Jane Amberg">
	<meta property="article:published_time" content="2025-03-01T10:00:00Z">
	<meta property="og:site_name" content="Example Blog">
	<meta name="description" content="Why silos form &amp; how to fix them.">
	</head></html>"#;
    let r = parse_webpage(html, "https://example.com/silos");
    assert_eq!((r.title.as_str(), r.kind.as_str(), r.year), ("On Silos", "webpage", Some(2025)));
    assert_eq!((r.family_names, r.journal.as_deref()), (vec!["Amberg".to_string()], Some("Example Blog")));
    assert_eq!(r.abstract_text.as_deref(), Some("Why silos form & how to fix them."));
}

#[test]
fn highwire_tags_make_it_an_article_and_expose_the_doi() {
    let html = r#"<meta name="citation_title" content="A Paper"><meta name="citation_author" content="Smith, Jane">
	<meta name="citation_journal_title" content="J. Things"><meta name="citation_doi" content="10.1234/abc">"#;
    let r = parse_webpage(html, "https://journal.example/a");
    assert_eq!(
        (r.kind.as_str(), r.authors, r.doi.as_deref()),
        ("article", vec!["Jane Smith".to_string()], Some("10.1234/abc"))
    );
}

#[test]
fn og_url_is_only_used_when_it_is_an_absolute_web_url() {
    let url =
        |own: &str, asked| parse_webpage(&format!(r#"<meta property="og:url" content="{own}">"#), asked).url.unwrap();
    assert_eq!(url("javascript:alert(1)", "https://example.com/a"), "https://example.com/a");
    assert_eq!(url("https://example.com/canonical", "https://example.com/a?x=1"), "https://example.com/canonical");
}

#[test]
fn numeric_entities_decode_and_out_of_range_ones_do_not_fail() {
    let r =
        parse_webpage(r#"<meta name="description" content="it&#x27;s &#8212; ok &#99999999;">"#, "https://example.com");
    assert_eq!(r.abstract_text.as_deref(), Some("it's — ok \u{fffd}"));
}

#[test]
fn data_name_attributes_are_not_mistaken_for_name() {
    let r = parse_webpage(r#"<meta data-name="author" name="description" content="D">"#, "https://example.com");
    assert_eq!((r.abstract_text.as_deref(), r.authors), (Some("D"), vec![]));
}

#[test]
fn crossref_urls_must_be_on_the_web() {
    let r = parse_csl(&json!({ "title": "T", "URL": "javascript:alert(1)" }), "10.1/x", "Crossref").unwrap();
    assert_eq!(r.url, None);
}

#[test]
fn pubmed_dates() {
    for (written, iso) in [
        ("2020 Dec 31", Some("2020-12-31")),
        ("2020 Jan-Feb", Some("2020-01")),
        ("2019 Spring", Some("2019")),
        ("2019", Some("2019")),
        ("", None),
    ] {
        assert_eq!(pubmed_date(written).as_deref(), iso, "{written}");
    }
}

#[test]
fn an_esummary_record_gives_title_authors_journal_date_and_doi() {
    let r = parse_pubmed(&serde_json::from_str(include_str!("fixtures/web/pubmed-esummary.json")).unwrap(), "33301246")
        .unwrap();
    assert_eq!(r.title, "Safety and Efficacy of the BNT162b2 mRNA Covid-19 Vaccine");
    assert_eq!((r.kind.as_str(), r.source.as_str()), ("article", "PubMed"));
    assert_eq!(
        (r.authors[0].as_str(), &r.family_names[..2]),
        ("F. P. Polack", &["Polack".to_string(), "Thomas".into()][..])
    );
    let group = "C4591001 Clinical Trial Group";
    assert_eq!(r.authors.last().unwrap(), group, "a group stays whole");
    assert_eq!(r.names.authors.last().unwrap(), &Some(PersonName::literal(group)));
    assert_eq!(r.journal.as_deref(), Some("The New England journal of medicine"));
    assert_eq!((r.date.as_deref(), r.year), (Some("2020-12-31"), Some(2020)));
    assert_eq!(
        (r.volume.as_deref(), r.issue.as_deref(), r.pages.as_deref()),
        (Some("383"), Some("27"), Some("2603-2615"))
    );
    assert_eq!(r.doi.as_deref(), Some("10.1056/NEJMoa2034577"));
    assert_eq!(r.url.as_deref(), Some("https://pubmed.ncbi.nlm.nih.gov/33301246/"));
}

#[test]
fn an_unknown_pmid_gives_nothing() {
    let unknown = json!({ "uid": "99999999999", "error": "cannot get document summary" });
    let answer = json!({ "result": { "uids": ["99999999999"], "99999999999": unknown } });
    assert_eq!(parse_pubmed(&answer, "99999999999"), None);
    assert_eq!(parse_pubmed(&json!(null), "1"), None);
}
