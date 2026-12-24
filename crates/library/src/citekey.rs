//! Citekeys, from a subset of Better BibTeX's formulas. The terms, joined by `+`:
//!
//! - `auth`: the first author's family name;
//! - `authors(n)`: the first n family names, together;
//! - `shorttitle(n, m)`: the first n significant words of the title, the first m with a capital;
//! - `veryshorttitle`: `shorttitle(1, 1)`;
//! - `title`: every significant word, with a capital;
//! - `year`: four digits;
//! - `"literal"` or `'literal'`: itself.
//!
//! A term but a literal may end with `.lower` or `.upper`.

use logic::lang::tr;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::{
    js::{re, trim},
    names::{family_of, parse_name},
    traits::LibraryError,
};

/// What a citekey is made of. `authors` are family names in order, whole names for organizations.
#[derive(Clone, Copy, Debug, Default)]
pub struct CitekeyInput<'a> {
    pub title: &'a str,
    pub authors: &'a [String],
    pub year: Option<i32>,
}

/// Better BibTeX's own list of the words a title key leaves out.
const SKIP: &str = "a ab aboard about above across after against al along amid among an and anti around as at before \
    behind below beneath beside besides between beyond but by d da das de del dell dello dei degli della delle dem den \
    der des despite die do down du during ein eine einem einen einer eines el en et except for from gli i il in inside \
    into is l la las le les like lo los near nor of off on onto or over past per plus round save since so some sur \
    than the through to toward towards un una unas uno unos under underneath une unlike until up upon versus via von \
    while with within without yet zu zum";

/// Without accents, and with the letters that have no plain form spelled out.
pub fn ascii_fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.nfkd().filter(|c| !is_combining_mark(*c)) {
        match c {
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'Æ' => out.push_str("AE"),
            'ø' => out.push('o'),
            'Ø' => out.push('O'),
            'ł' => out.push('l'),
            'Ł' => out.push('L'),
            'đ' => out.push('d'),
            'Đ' => out.push('D'),
            'œ' => out.push_str("oe"),
            'Œ' => out.push_str("OE"),
            'þ' => out.push_str("th"),
            'Þ' => out.push_str("Th"),
            _ => out.push(c),
        }
    }
    out
}

/// In ASCII, letters and digits only.
pub fn fold(s: &str) -> String {
    ascii_fold(s).chars().filter(char::is_ascii_alphanumeric).collect()
}

/// The words of a title, as Better BibTeX splits it. Apostrophes, hyphens and periods join ("Paul's" is
/// "Pauls", "Amazon.com" is "Amazoncom"); spaces and any other punctuation split ("24:14" is "24", "14").
pub fn title_words(title: &str) -> Vec<String> {
    let joined = title.replace(['\'', '\u{2019}', '\u{2bc}', '`', '.', '-', '\u{2010}', '\u{2011}'], "");
    re!(r"[^\p{L}\p{N}]+").split(&joined).map(fold).filter(|w| !w.is_empty()).collect()
}

fn significant(title: &str) -> Vec<String> {
    let mut words = title_words(title);
    words.retain(|w| !SKIP.split(' ').any(|skipped| w.eq_ignore_ascii_case(skipped)));
    words
}

fn capital(w: &str) -> String {
    let mut chars = w.chars();
    chars.next().map(|first| first.to_ascii_uppercase()).into_iter().chain(chars).collect()
}

/// Family names keep periods and hyphens ("abbott-smith", "a.benwagner"), as in Better BibTeX.
fn family_name(name: &str) -> String {
    ascii_fold(name).chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Kept,
    Lower,
    Upper,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    Literal(String),
    /// The first `count` family names.
    Authors {
        count: usize,
        case: Case,
    },
    /// The first `count` significant words of the title, the first `capitals` with a capital.
    Title {
        count: usize,
        capitals: usize,
        case: Case,
    },
    Year,
}

/// Reads a formula. The error says, for the user, which term is not one.
pub fn parse_pattern(pattern: &str) -> Result<Vec<Term>, LibraryError> {
    pattern.split('+').map(trim).filter(|raw| !raw.is_empty()).map(parse_term).collect()
}

fn parse_term(raw: &str) -> Result<Term, LibraryError> {
    let quoted = |q: char| raw.strip_prefix(q)?.strip_suffix(q);
    if let Some(text) = quoted('"').or_else(|| quoted('\'')) {
        return Ok(Term::Literal(text.to_string()));
    }
    let Some(m) = re!(r"^([a-zA-Z]+)(?:\(([^)]*)\))?(?:\.(lower|upper))?$").captures(raw) else {
        let why = tr("Unrecognised citekey term", "Terme de clé de citation non reconnu");
        return Err(LibraryError::Invalid(format!("{why}: {raw}")));
    };
    let args: Vec<&str> =
        m.get(2).map_or("", |a| a.as_str()).split(',').map(trim).filter(|arg| !arg.is_empty()).collect();
    // A count that is not a number takes nothing, as in the plugin.
    let arg =
        |i: usize, default: usize| args.get(i).map_or(default, |arg| arg.parse::<f64>().map_or(0, |n| n as usize));
    let case = match m.get(3).map(|c| c.as_str()) {
        Some("lower") => Case::Lower,
        Some(_) => Case::Upper,
        None => Case::Kept,
    };
    match m[1].to_ascii_lowercase().as_str() {
        "auth" => Ok(Term::Authors { count: 1, case }),
        "authors" => Ok(Term::Authors { count: arg(0, 1), case }),
        "shorttitle" => Ok(Term::Title { count: arg(0, 3), capitals: arg(1, 0), case }),
        "veryshorttitle" => Ok(Term::Title { count: 1, capitals: 1, case }),
        "title" => Ok(Term::Title { count: usize::MAX, capitals: usize::MAX, case }),
        "year" => Ok(Term::Year),
        name => {
            let why = tr("Unsupported citekey function", "Fonction de clé de citation non prise en charge");
            Err(LibraryError::Invalid(format!("{why}: {name}")))
        }
    }
}

/// The citekey a formula gives, "untitled" when it gives nothing.
pub fn generate_citekey(input: &CitekeyInput, pattern: &str) -> Result<String, LibraryError> {
    let cased = |s: String, case: Case| match case {
        Case::Kept => s,
        Case::Lower => s.to_ascii_lowercase(),
        Case::Upper => s.to_ascii_uppercase(),
    };
    let mut out = String::new();
    for term in parse_pattern(pattern)? {
        match term {
            Term::Literal(text) => out.push_str(&text),
            Term::Authors { count, case } => {
                let names = input.authors.iter().filter(|a| !a.is_empty()).take(count);
                out.push_str(&cased(names.map(|a| family_name(a)).collect(), case));
            }
            Term::Title { count, capitals, case } => {
                let words = significant(input.title).into_iter().take(count).enumerate();
                out.push_str(&cased(words.map(|(i, w)| if i < capitals { capital(&w) } else { w }).collect(), case));
            }
            Term::Year => {
                let year = input.year.map(|y| y.to_string()).unwrap_or_default();
                out.push_str(re!(r"\d{4}").find(&year).map_or("", |y| y.as_str()));
            }
        }
    }
    Ok(if out.is_empty() { "untitled".to_string() } else { out })
}

/// The first free key of `key`, `keya`, `keyb`… `keyz`, `keyaa`…, as Better BibTeX tells them apart.
pub fn disambiguate(key: &str, taken: impl Fn(&str) -> bool) -> Result<String, LibraryError> {
    let letters = || (b'a'..=b'z').map(char::from);
    let two = letters().flat_map(|first| letters().map(move |second| format!("{key}{first}{second}")));
    std::iter::once(key.to_string())
        .chain(letters().map(|l| format!("{key}{l}")))
        .chain(two)
        .find(|k| !taken(k))
        .ok_or_else(|| {
            let why = tr("No citekey is free for", "Aucune clé de citation libre pour");
            LibraryError::Invalid(format!("{why} {key}"))
        })
}

/// The family name a citekey uses, from "First Last", "Last, First", "{Organization}" or the name of an
/// organization, which is used whole.
pub fn family_from_full_name(name: &str) -> String {
    let family = family_of(&parse_name(name));
    if family.is_empty() { trim(name).to_string() } else { family }
}
