//! Finds and normalizes the identifiers of a source: ISBN, DOI, arXiv, PubMed, web address.

use crate::js::{decode_uri_component, re, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdentifierKind {
    Isbn,
    Doi,
    Arxiv,
    Pmid,
    Url,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identifier {
    pub kind: IdentifierKind,
    pub value: String,
}

impl Identifier {
    pub fn new(kind: IdentifierKind, value: &str) -> Identifier {
        Identifier { kind, value: value.to_string() }
    }
}

/// The identifier of an arXiv paper, bare, after "arXiv:", or in the address of its page or PDF. Papers
/// up to 2007-03 are written `hep-th/9901001` or `math.GT/0309136v1`, later ones `2303.08774`.
fn arxiv_id(s: &str) -> Option<&str> {
    let id = re!(concat!(
        r"(?i)^(?:arxiv:\s*|https?://(?:www\.|export\.)?arxiv\.org/(?:abs|pdf)/)?",
        r"(\d{4}\.\d{4,5}(?:v\d+)?|[a-z]+(?:-[a-z]+)*(?:\.[a-z]{2})?/\d{7}(?:v\d+)?)(?:\.pdf)?$"
    ));
    Some(id.captures(s)?.get(1)?.as_str())
}

/// The number of a PubMed record, after "PMID" or in the address of its page. A bare number is not taken
/// for one.
fn pubmed_id(s: &str) -> Option<&str> {
    let id = re!(concat!(
        r"(?i)^(?:pmid:?\s*|https?://(?:pubmed\.ncbi\.nlm\.nih\.gov|(?:www\.)?ncbi\.nlm\.nih\.gov/pubmed)/)",
        r"(\d{1,9})/?(?:[?#]\S*)?$"
    ));
    Some(id.captures(s)?.get(1)?.as_str())
}

/// The PubMed number in the address of a PubMed record.
pub fn pubmed_id_from_url(url: &str) -> Option<String> {
    let url = trim(url);
    re!("(?i)^https?://").is_match(url).then(|| pubmed_id(url).map(String::from))?
}

/// An ISBN without its spaces and hyphens, if its check digit is right.
pub fn normalize_isbn(raw: &str) -> Option<String> {
    let s = re!(r"(?i)^isbn(?:-1[03])?:?\s*").replace(raw, "");
    let s = re!(r"[\s-]").replace_all(&s, "").to_uppercase();
    let digits: Vec<u32> = s.chars().map_while(|c| c.to_digit(10)).collect();
    let valid = match (s.len(), digits.len()) {
        (13, 13) => isbn13_check(&digits) == digits[12],
        (10, 10) => isbn10_sum(&digits, digits[9]).is_multiple_of(11),
        (10, 9) if s.ends_with('X') => isbn10_sum(&digits, 10).is_multiple_of(11),
        _ => false,
    };
    valid.then_some(s)
}

/// The check digit after the first twelve digits of an ISBN-13.
fn isbn13_check(digits: &[u32]) -> u32 {
    let sum: u32 = digits.iter().take(12).enumerate().map(|(i, d)| if i % 2 == 1 { d * 3 } else { *d }).sum();
    (10 - sum % 10) % 10
}

fn isbn10_sum(digits: &[u32], check: u32) -> u32 {
    digits.iter().take(9).zip((2..=10).rev()).map(|(d, weight)| d * weight).sum::<u32>() + check
}

/// A valid ISBN as an ISBN-13, to compare two. An ISBN-10 becomes 978, its first nine digits and a new
/// check digit; an ISBN that starts with 979 has no ISBN-10 form.
pub fn canonical_isbn(raw: &str) -> Option<String> {
    let s = normalize_isbn(raw)?;
    if s.len() == 13 {
        return Some(s);
    }
    let first12 = format!("978{}", &s[..9]);
    let digits: Vec<u32> = first12.chars().filter_map(|c| c.to_digit(10)).collect();
    Some(format!("{first12}{}", isbn13_check(&digits)))
}

/// A whole DOI: its prefix, a slash, then anything but spaces. Old ones hold `<>;()`.
fn is_doi(s: &str) -> bool {
    re!(r"^10\.\d{4,9}/\S+$").is_match(s)
}

/// A DOI given as such, without what comes before it or its URL escapes, and otherwise as it is.
pub fn normalize_doi(raw: &str) -> Option<String> {
    let s = re!(r"(?i)^doi:\s*").replace(trim(raw), "");
    let s = re!(r"(?i)^https?://(?:dx\.)?doi\.org/").replace(&s, "");
    // What cannot be decoded was not encoded.
    let decoded = decode_uri_component(&s).unwrap_or_else(|| s.to_string());
    let doi = trim(&decoded);
    is_doi(doi).then(|| doi.to_string())
}

/// A DOI found in prose, without the punctuation of the sentence around it; brackets that pair up stay.
/// Brackets are counted once, then followed as characters go: the text may come from a hostile PDF.
fn trim_doi(candidate: &str) -> &str {
    const PAIRS: [(u8, u8); 3] = [(b'(', b')'), (b'[', b']'), (b'<', b'>')];
    let bytes = candidate.as_bytes();
    // How many more of each closing bracket than of its opening one.
    let mut extra = PAIRS.map(|(open, close)| {
        let count = |b| bytes.iter().filter(|x| **x == b).count() as isize;
        count(close) - count(open)
    });
    let mut end = bytes.len();
    while end > 0 {
        let last = bytes[end - 1];
        if let Some(i) = PAIRS.iter().position(|(_, close)| *close == last).filter(|i| extra[*i] > 0) {
            extra[i] -= 1;
        } else if !b".,;:'!?".contains(&last) {
            break;
        }
        end -= 1;
    }
    &candidate[..end]
}

/// What was typed to add a source, as an identifier.
pub fn detect_identifier(input: &str) -> Option<Identifier> {
    use IdentifierKind::*;
    let s = trim(input);
    if let Some(id) = arxiv_id(s) {
        return Some(Identifier::new(Arxiv, id));
    }
    if re!(r"(?i)^(doi:|https?://(dx\.)?doi\.org/|10\.\d{4,9}/)").is_match(s)
        && let Some(doi) = normalize_doi(s)
    {
        return Some(Identifier::new(Doi, &doi));
    }
    if let Some(id) = pubmed_id(s) {
        return Some(Identifier::new(Pmid, id));
    }
    if let Some(isbn) = normalize_isbn(s) {
        return Some(Identifier::new(Isbn, &isbn));
    }
    if re!(r"(?i)^https?://\S+$").is_match(s) {
        return Some(Identifier::new(Url, s));
    }
    re!(r"^[\w-]+(\.[\w-]+)+(/\S*)?$").is_match(s).then(|| Identifier::new(Url, &format!("https://{s}")))
}

/// The first DOI, else the first ISBN, else the first PMID in running text, such as the opening pages of
/// a PDF.
pub fn find_identifier_in_text(text: &str) -> Option<Identifier> {
    let doi = re!(r#"\b10\.\d{4,9}/[^\s"]+"#).find_iter(text).map(|m| trim_doi(m.as_str())).find(|d| is_doi(d));
    if let Some(doi) = doi {
        return Some(Identifier::new(IdentifierKind::Doi, doi));
    }
    let isbn = re!(r"(?i)ISBN(?:-1[03])?:?\s*((?:97[89][\s-]?)?(?:\d[\s-]?){9}[\dX])")
        .captures_iter(text)
        .find_map(|m| normalize_isbn(&m[1]));
    if let Some(isbn) = isbn {
        return Some(Identifier::new(IdentifierKind::Isbn, &isbn));
    }
    let pmid = re!(r"\bPMID:?\s*(\d{1,9})\b").captures(text)?;
    Some(Identifier::new(IdentifierKind::Pmid, &pmid[1]))
}
