use super::{KindleBook, kindle_authors};
use crate::{citekey::family_from_full_name, duplicates::normalize_title, js::re};

fn main_title(title: &str) -> String {
    let title = re!(r"(?:\s*\([^()]*\))+\s*$").replace(title, "");
    normalize_title(re!(r"\s*:\s+").split(&title).next().unwrap_or_default())
}

const NUMBER_WORDS: [&str; 13] =
    ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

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
    let less = |i: usize| values.get(i + 1).is_some_and(|next| values[i] < *next);
    let (taken, added): (Vec<_>, Vec<_>) = (0..values.len()).partition(|i| less(*i));
    let sum = |places: Vec<usize>| places.into_iter().map(|i| values[i]).sum::<u64>();
    Some(sum(added) - sum(taken))
}

pub fn volume_of(title: &str) -> Option<u64> {
    let named = re!(r"\b(?i:vol(?:ume)?|part|book|bk|tome)\.?\s+(\d+|[A-Za-z]+)\b").captures(title)?;
    let number = named[1].to_lowercase();
    if number.bytes().all(|b| b.is_ascii_digit()) {
        return Some(number.parse().unwrap_or(u64::MAX));
    }
    let word = NUMBER_WORDS.iter().position(|w| *w == number).map(|n| n as u64);
    word.or_else(|| roman(&number))
}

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
    let family = normalize_title(&family_from_full_name(first));
    families.iter().any(|f| normalize_title(f) == family)
}
