//! Identifiers, ported from the plugin's `identifiers.test.ts`. Its cases on templates and file names
//! are in `template.rs`.

use library::identifiers::{
    Identifier, IdentifierKind::*, canonical_isbn, detect_identifier, find_identifier_in_text, normalize_doi,
    normalize_isbn, pubmed_id_from_url,
};

const ASCE: &str = "10.1061/(ASCE)0733-9437(1993)119:2(334)";
const WILEY: &str = "10.1002/(SICI)1099-0844(199912)17:4<290::AID-CBF849>3.0.CO;2-P";

fn found(text: &str) -> String {
    find_identifier_in_text(text).map(|i| i.value).unwrap_or_default()
}

#[test]
fn detects_isbn_13_with_hyphens() {
    assert_eq!(detect_identifier("978-0-14-312837-3"), Some(Identifier::new(Isbn, "9780143128373")));
}

#[test]
fn detects_isbn_10_with_x_check_digit() {
    assert_eq!(normalize_isbn("0-8044-2957-X").as_deref(), Some("080442957X"));
}

#[test]
fn rejects_a_bad_isbn_checksum() {
    assert_eq!(normalize_isbn("9780143128374"), None);
}

#[test]
fn detects_dois_in_several_forms() {
    for s in ["10.1000/xyz123", "doi:10.1000/xyz123", "https://doi.org/10.1000/xyz123"] {
        assert_eq!(detect_identifier(s), Some(Identifier::new(Doi, "10.1000/xyz123")));
    }
}

#[test]
fn detects_arxiv_ids() {
    assert_eq!(detect_identifier("arXiv:2303.08774"), Some(Identifier::new(Arxiv, "2303.08774")));
    assert_eq!(detect_identifier("https://arxiv.org/abs/2303.08774v2"), Some(Identifier::new(Arxiv, "2303.08774v2")));
}

#[test]
fn detects_urls_adding_a_scheme_when_missing() {
    let page = Some(Identifier::new(Url, "https://example.com/a"));
    assert_eq!(detect_identifier("https://example.com/a"), page);
    assert_eq!(detect_identifier("example.com/a"), page);
    assert_eq!(detect_identifier("just some words"), None);
    assert_eq!(detect_identifier("  "), None);
}

#[test]
fn finds_a_doi_or_isbn_in_pdf_text() {
    assert_eq!(
        find_identifier_in_text("Published as doi: 10.5555/12345678. All rights"),
        Some(Identifier::new(Doi, "10.5555/12345678"))
    );
    assert_eq!(
        find_identifier_in_text("ISBN 978-0-14-312837-3 Printed in USA"),
        Some(Identifier::new(Isbn, "9780143128373"))
    );
}

#[test]
fn pubmed_ids_are_named_or_in_a_record_url() {
    for s in ["PMID: 12345678", "pmid12345678", "https://pubmed.ncbi.nlm.nih.gov/12345678/?x=1"] {
        assert_eq!(detect_identifier(s), Some(Identifier::new(Pmid, "12345678")), "{s}");
    }
    assert_eq!(detect_identifier("12345678"), None, "a bare number is not one");
    assert_eq!(pubmed_id_from_url(" https://www.ncbi.nlm.nih.gov/pubmed/12345678 ").as_deref(), Some("12345678"));
    assert_eq!(pubmed_id_from_url("PMID: 12345678"), None);
    assert_eq!(find_identifier_in_text("(PMID: 123)"), Some(Identifier::new(Pmid, "123")));
    let both = find_identifier_in_text("PMID: 12345678 and doi:10.1000/x");
    assert_eq!(both, Some(Identifier::new(Doi, "10.1000/x")), "a DOI comes before it");
}

#[test]
fn explicit_dois_keep_legacy_punctuation() {
    for d in [ASCE, WILEY] {
        assert_eq!(normalize_doi(d).as_deref(), Some(d));
        assert_eq!(detect_identifier(d), Some(Identifier::new(Doi, d)));
        let encoded: String = url::form_urlencoded::byte_serialize(d.as_bytes()).collect();
        assert_eq!(detect_identifier(&format!("https://doi.org/{encoded}")), Some(Identifier::new(Doi, d)));
    }
    assert_eq!(normalize_doi("10.1234/a").as_deref(), Some("10.1234/a"));
}

#[test]
fn dois_in_prose_lose_only_surrounding_punctuation() {
    assert_eq!(found(&format!("see doi:{ASCE}. Next")), ASCE);
    assert_eq!(found(&format!("(doi: {ASCE})")), ASCE);
    assert_eq!(found(&format!("DOI {WILEY}, received")), WILEY);
    assert_eq!(found("(see 10.1000/xyz123)."), "10.1000/xyz123");
    assert_eq!(found("doi 10.1234/a; other"), "10.1234/a");
}

#[test]
fn canonical_isbns_make_isbn_10_and_isbn_13_comparable() {
    assert_eq!(canonical_isbn("014312837X"), canonical_isbn("9780143128373"));
    assert_eq!(canonical_isbn("0-14-312837-X").as_deref(), Some("9780143128373"));
    assert_eq!(canonical_isbn("080442957X").as_deref(), Some("9780804429573"));
    assert_eq!(canonical_isbn("9791034304370").as_deref(), Some("9791034304370"));
    assert_eq!(canonical_isbn("0143128370"), None);
}

#[test]
fn detects_old_scheme_arxiv_ids() {
    for (input, value) in [
        ("hep-th/9901001", "hep-th/9901001"),
        ("arXiv:hep-th/9901001", "hep-th/9901001"),
        ("math.GT/0309136v1", "math.GT/0309136v1"),
        ("https://arxiv.org/abs/hep-th/9901001v2", "hep-th/9901001v2"),
        ("https://arxiv.org/pdf/cond-mat/0207270.pdf", "cond-mat/0207270"),
        ("arXiv:2303.08774", "2303.08774"),
    ] {
        assert_eq!(detect_identifier(input), Some(Identifier::new(Arxiv, value)), "{input}");
    }
}

#[test]
fn doi_trimming_stays_linear_on_hostile_pdf_text() {
    let start = std::time::Instant::now();
    assert_eq!(found(&format!("10.1000/a{}", ")".repeat(40000))), "10.1000/a");
    assert_eq!(found(&format!("10.1000/a({}", ")".repeat(40000))), "10.1000/a()");
    assert_eq!(found(&format!("10.1000/a{}", ".,;)]>".repeat(20000))), "10.1000/a");
    assert!(start.elapsed().as_millis() < 1000, "took {:?}", start.elapsed());
}
