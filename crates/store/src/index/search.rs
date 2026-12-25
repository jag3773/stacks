//! Search in the whole vault. The full-text table finds the notes and ranks them; the passage shown is read
//! from the file, so the index does not hold a second copy of the vault.

use logic::{lang::fold, path::VaultPath, rank::Words};

use super::{Index, read::path};

/// A note found by a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub path: VaultPath,
    pub title: String,
    /// The line where the first word is, shortened; empty when only the title or an alias has it.
    pub snippet: String,
}

impl Index {
    /// The notes that hold every word of `query`, or a word that starts so, whatever the case and accents.
    /// Those with the words in their name, heading or aliases come first. A word inside another is not
    /// found (`cat` in `concatenate`), except in the scripts that put no space between words.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let Some(wanted) = expression(query) else { return Vec::new() };
        let sql = "SELECT f.path, f.title, f.state FROM
                     (SELECT rowid, bm25(search, 10.0, 1.0) AS score FROM search WHERE search MATCH ?1
                      ORDER BY score LIMIT ?2) found
                   JOIN files f ON f.id = found.rowid ORDER BY found.score, f.path";
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let found = self.list(sql, rusqlite::params![wanted, limit], |row| {
            Ok((path(row.get(0)?), row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
        });
        let words = Words::of(query);
        let hit = |(path, title, state): (VaultPath, String, i64)| {
            let text = if state == 0 { self.vault.read_text(&path).unwrap_or_default() } else { String::new() };
            SearchHit { snippet: passage(&text, query, &words), path, title }
        };
        found.into_iter().map(hit).collect()
    }
}

/// `query` as the full-text table reads it: each word between quotes, whole or as a beginning, all of them
/// wanted. `None` when it holds no letter nor digit.
fn expression(query: &str) -> Option<String> {
    let words: Vec<String> = query
        .split_whitespace()
        .filter(|word| word.contains(char::is_alphanumeric))
        .map(|word| format!("\"{}\"*", spread(word).replace('"', "\"\"")))
        .collect();
    (!words.is_empty()).then(|| words.join(" AND "))
}

/// The passage to show: where the first word is as written, or else without its accents.
fn passage(text: &str, query: &str, words: &Words) -> String {
    let shown = words.snippet(text);
    let Some(first) = query.split_whitespace().next().filter(|_| shown.is_empty()).map(fold) else { return shown };
    let line = text.lines().find(|line| fold(line).contains(&first)).unwrap_or_default().trim();
    let cut = if line.chars().count() > 80 { "…" } else { "" };
    line.chars().take(80).collect::<String>() + cut
}

/// The text with a space around each letter of the scripts that put none between words (Chinese, Japanese,
/// Thai, Lao, Burmese, Khmer, Tibetan): each letter is then a word, and a word a sequence of them. A vowel
/// sign stays with its letter.
pub(super) fn spread(text: &str) -> String {
    if text.is_ascii() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    for c in text.chars() {
        if unspaced(c) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// A letter that starts a syllable in a script without spaces. The signs written above, below or after a
/// letter are not alphabetic starts: `is_alphabetic` holds for some of them, so they are left out by range.
fn unspaced(c: char) -> bool {
    matches!(c,
        '\u{e01}'..='\u{e30}' | '\u{e40}'..='\u{e46}'       // Thai
        | '\u{e81}'..='\u{eb0}' | '\u{ec0}'..='\u{ec6}'     // Lao
        | '\u{f40}'..='\u{f6c}'                             // Tibetan
        | '\u{1000}'..='\u{102a}'                           // Burmese
        | '\u{1780}'..='\u{17b3}'                           // Khmer
        | '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30fa}' // Japanese
        | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_cannot_break_the_expression() {
        assert_eq!(expression("two words").unwrap(), "\"two\"* AND \"words\"*");
        assert_eq!(
            expression("say \"hi\" OR NOT* (x").unwrap(),
            "\"say\"* AND \"\"\"hi\"\"\"* AND \"OR\"* AND \"NOT*\"* AND \"(x\"*"
        );
        assert_eq!((expression("-> *"), expression("  ")), (None, None));
    }

    #[test]
    fn letters_without_spaces_are_set_apart() {
        assert_eq!(spread("Jean 3:16 été"), "Jean 3:16 été");
        assert_eq!(spread("起初神"), " 起 初 神");
        // Khmer: the subscript sign and the vowels stay with the letter before them.
        assert_eq!(spread("ព្រះ").matches(' ').count(), 2);
    }
}
