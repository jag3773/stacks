//! The groups of three letters that say which pages to read for a search. What `Wanted::find` finds is in a page that
//! `indexed` gives every group of: a test holds them to it.

use std::collections::BTreeSet;

use super::{HYPHENS, NARROWING, SOFT, is_hyphen, is_unspaced};

/// A letter whatever its case, the same for all those an expression that ignores case takes for one: `ς`, `σ` and `Σ`.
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

/// What the index cuts in groups of three letters for a page and what follows it. Spaces are one, and none where a line
/// ends in a script written without. A hyphen that cuts a word is followed by the two next letters, then the second part
/// starts again: a group of three letters reaches no further.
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
            // One that does not show is no part of its word.
            None if c == SOFT => {}
            None => out.push(c),
        }
    }
    out
}

/// The space from `start` to `end` is the end of a line between two letters of a script written without spaces.
fn goes_on(whole: &[char], start: usize, end: usize) -> bool {
    let is = |at: Option<usize>| at.and_then(|at| whole.get(at)).is_some_and(|c| is_unspaced(*c));
    whole[start..end].contains(&'\n') && is(start.checked_sub(1)) && is(Some(end))
}

/// Where the next line starts, if the one at `i` holds nothing more.
fn line_after(whole: &[char], i: usize) -> Option<usize> {
    let end = i + whole[i..].iter().take_while(|c| matches!(c, ' ' | '\t' | '\r')).count();
    let blank = || whole[end..].iter().take_while(|c| c.is_whitespace()).count();
    (whole.get(end) == Some(&'\n')).then(|| end + blank())
}

/// The two letters a word goes on with at `i`, the start of a line. It may be cut again after the first.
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
            // Nothing was between the two cuts: no word is cut so.
            Some(Some(_)) if out.is_empty() => break,
            Some(Some(next)) => i = next,
            Some(None) if c == SOFT => {}
            Some(None) => break,
        }
    }
    out
}

/// The groups of three letters of a search. None holds a hyphen: a page may have another there, or none. Nor a space
/// beside a letter of a script without them: the page may have a line end there.
pub(super) fn query_grams(query: &str) -> Vec<String> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let text: Vec<char> = words.join(" ").chars().take(NARROWING).flat_map(plain).collect();
    let says = |gram: &&[char]| {
        !gram.iter().any(|c| is_hyphen(*c)) && !(gram.contains(&' ') && gram.iter().any(|c| is_unspaced(*c)))
    };
    let grams: BTreeSet<String> = text.windows(3).filter(says).map(|gram| gram.iter().collect()).collect();
    grams.into_iter().collect()
}
