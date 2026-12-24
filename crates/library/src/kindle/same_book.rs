//! Whether a reference is the book of a Kindle note.

use unicode_normalization::UnicodeNormalization;

use super::{KindleBook, kindle_authors};
use crate::{
    citekey::family_from_full_name,
    js::{re, trim},
};

/// A title to compare: no accents, small letters, one space for anything that is not a letter or a digit.
fn normalized(title: &str) -> String {
    let plain: String = title.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    trim(&re!(r"[^\p{L}\p{N}]+").replace_all(&plain.to_lowercase(), " ")).to_string()
}

/// A title before its subtitle, without the series or the edition Amazon puts in brackets at its end:
/// "Mistborn (The Mistborn Saga Book 1)", "Mere Christianity (C.S. Lewis Signature Classics)".
fn main_title(title: &str) -> String {
    let title = re!(r"(?:\s*\([^()]*\))+\s*$").replace(title, "");
    normalized(re!(r"\s*:\s+").split(&title).next().unwrap_or_default())
}

const NUMBER_WORDS: [&str; 13] =
    ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

/// A number in roman numerals, up to 399.
fn roman(s: &str) -> Option<u64> {
    if s.is_empty() || !re!(r"^c{0,3}(xc|xl|l?x{0,3})(ix|iv|v?i{0,3})$").is_match(s) {
        return None;
    }
    let value = |c: char| match c {
        'i' => 1,
        'v' => 5,
        'x' => 10,
        'l' => 50,
        _ => 100,
    };
    let values: Vec<u64> = s.chars().map(value).collect();
    // A numeral before a greater one is taken away.
    let less = |i: usize| values.get(i + 1).is_some_and(|next| values[i] < *next);
    let (taken, added): (Vec<_>, Vec<_>) = (0..values.len()).partition(|i| less(*i));
    let sum = |places: Vec<usize>| places.into_iter().map(|i| values[i]).sum::<u64>();
    Some(sum(added) - sum(taken))
}

/// The number of the volume, part or book a title names: "Volume 2", "Vol. II", "Book One".
pub fn volume_of(title: &str) -> Option<u64> {
    let named = re!(r"\b(?i:vol(?:ume)?|part|book|bk|tome)\.?\s+(\d+|[A-Za-z]+)\b").captures(title)?;
    let number = named[1].to_lowercase();
    if number.bytes().all(|b| b.is_ascii_digit()) {
        return Some(number.parse().unwrap_or(u64::MAX));
    }
    let word = NUMBER_WORDS.iter().position(|w| *w == number).map(|n| n as u64);
    word.or_else(|| roman(&number))
}

/// Whether the reference with this title and these family names is the Kindle book: the same title before
/// any subtitle or series, which Amazon adds, and the book's first author among the names. Two titles
/// that each name another volume are two books. The ISBN of a Kindle edition is rarely the printed one's,
/// so identifiers are not enough.
pub fn same_book(book: &KindleBook, title: &str, families: &[String]) -> bool {
    let wanted = main_title(&book.title);
    let authors = kindle_authors(&book.author);
    let Some(first) = authors.first().filter(|_| !wanted.is_empty() && main_title(title) == wanted) else {
        return false;
    };
    if let (Some(a), Some(b)) = (volume_of(&book.title), volume_of(title))
        && a != b
    {
        return false;
    }
    let family = normalized(&family_from_full_name(first));
    families.iter().any(|f| normalized(f) == family)
}
