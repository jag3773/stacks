use std::collections::BTreeSet;

use super::{HYPHENS, NARROWING, SOFT, is_hyphen, is_unspaced};

fn plain(c: char) -> impl Iterator<Item = char> {
    let c = match c {
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        c => c,
    };
    let mut upper = c.to_uppercase();
    let c = match (upper.next(), upper.next()) {
        (Some(one), None) => one,
        _ => c,
    };
    c.to_lowercase()
}

pub fn indexed(page: &str, next: &str) -> String {
    let whole: Vec<char> = page.chars().chain(next.chars()).collect();
    let mut out = String::with_capacity(whole.len() + whole.len() / 16);
    let mut i = 0;
    while let Some(&c) = whole.get(i) {
        i += 1;
        if c.is_whitespace() {
            let start = i - 1;
            i += whole[i..].iter().take_while(|c| c.is_whitespace()).count();
            if !goes_on(&whole, start, i) {
                out.push(' ');
            }
            continue;
        }
        if !HYPHENS.contains(&c) {
            out.extend(plain(c));
            continue;
        }
        match line_after(&whole, i) {
            Some(start) => {
                i = start;
                out.push_str(&next_letters(&whole, i));
                out.push(' ');
            }
            None if c == SOFT => {}
            None => out.push(c),
        }
    }
    out
}

fn goes_on(whole: &[char], start: usize, end: usize) -> bool {
    let is = |at: Option<usize>| at.and_then(|at| whole.get(at)).is_some_and(|c| is_unspaced(*c));
    whole[start..end].contains(&'\n') && is(start.checked_sub(1)) && is(Some(end))
}

fn line_after(whole: &[char], i: usize) -> Option<usize> {
    let end = i + whole[i..].iter().take_while(|c| matches!(c, ' ' | '\t' | '\r')).count();
    let blank = || whole[end..].iter().take_while(|c| c.is_whitespace()).count();
    (whole.get(end) == Some(&'\n')).then(|| end + blank())
}

fn next_letters(whole: &[char], mut i: usize) -> String {
    let mut out = String::new();
    while out.chars().count() < 2
        && let Some(&c) = whole.get(i)
    {
        i += 1;
        if c.is_whitespace() {
            let start = i - 1;
            i += whole[i..].iter().take_while(|c| c.is_whitespace()).count();
            if out.is_empty() || !goes_on(whole, start, i) {
                break;
            }
            continue;
        }
        match HYPHENS.contains(&c).then(|| line_after(whole, i)) {
            None => out.extend(plain(c)),
            Some(Some(_)) if out.is_empty() => break,
            Some(Some(next)) => i = next,
            Some(None) if c == SOFT => {}
            Some(None) => break,
        }
    }
    out
}

pub(super) fn query_grams(query: &str) -> Vec<String> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let text: Vec<char> = words.join(" ").chars().take(NARROWING).flat_map(plain).collect();
    let says = |gram: &&[char]| {
        !gram.iter().any(|c| is_hyphen(*c)) && !(gram.contains(&' ') && gram.iter().any(|c| is_unspaced(*c)))
    };
    let grams: BTreeSet<String> = text.windows(3).filter(says).map(|gram| gram.iter().collect()).collect();
    grams.into_iter().collect()
}
