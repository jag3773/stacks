use logic::{lang::fold, path::VaultPath, rank::Words};

use super::{Index, read::path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub path: VaultPath,
    pub title: String,
    pub snippet: String,
}

impl Index {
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

fn expression(query: &str) -> Option<String> {
    let words: Vec<String> = query
        .split_whitespace()
        .filter(|word| word.contains(char::is_alphanumeric))
        .map(|word| format!("\"{}\"*", spread(word).replace('"', "\"\"")))
        .collect();
    (!words.is_empty()).then(|| words.join(" AND "))
}

fn passage(text: &str, query: &str, words: &Words) -> String {
    let shown = words.snippet(text);
    let Some(first) = query.split_whitespace().next().filter(|_| shown.is_empty()).map(fold) else { return shown };
    let line = text.lines().find(|line| fold(line).contains(&first)).unwrap_or_default().trim();
    let cut = if line.chars().count() > 80 { "…" } else { "" };
    line.chars().take(80).collect::<String>() + cut
}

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

fn unspaced(c: char) -> bool {
    matches!(c,
        '\u{e01}'..='\u{e30}' | '\u{e40}'..='\u{e46}'
        | '\u{e81}'..='\u{eb0}' | '\u{ec0}'..='\u{ec6}'
        | '\u{f40}'..='\u{f6c}'
        | '\u{1000}'..='\u{102a}'
        | '\u{1780}'..='\u{17b3}'
        | '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30fa}'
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
        assert_eq!(spread("John 3:16 café"), "John 3:16 café");
        assert_eq!(spread("起初神"), " 起 初 神");
        assert_eq!(spread("ព្រះ").matches(' ').count(), 2);
    }
}
