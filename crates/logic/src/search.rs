use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

pub fn find(text: &str, query: &str, case: bool, word: bool) -> Vec<Range<usize>> {
    let fold = |c: char| -> Vec<char> { if case { vec![c] } else { c.to_lowercase().collect() } };
    let query: Vec<char> = query.chars().flat_map(fold).collect();
    let matched = |rest: &str| -> Option<usize> {
        let mut k = 0;
        for (i, c) in rest.char_indices() {
            if k == query.len() {
                return Some(i);
            }
            for folded in fold(c) {
                if query.get(k) != Some(&folded) {
                    return None;
                }
                k += 1;
            }
        }
        (k == query.len()).then_some(rest.len())
    };
    let inside = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut found = Vec::new();
    let mut at = 0;
    while !query.is_empty() && at < text.len() {
        let step = text[at..].chars().next().map_or(1, char::len_utf8);
        match matched(&text[at..]) {
            Some(len)
                if !word || !(inside(text[..at].chars().next_back()) || inside(text[at + len..].chars().next())) =>
            {
                found.push(at..at + len);
                at += len.max(step);
            }
            _ => at += step,
        }
    }
    found
}

pub fn replacements(
    text: &str,
    query: &str,
    with: &str,
    FindOptions { case, word, regex }: FindOptions,
) -> Vec<(Range<usize>, String)> {
    if !regex {
        return find(text, query, case, word).into_iter().map(|hit| (hit, with.to_string())).collect();
    }
    let pattern = if word { format!(r"\b(?:{query})\b") } else { query.to_string() };
    let Ok(pattern) = regex::RegexBuilder::new(&pattern).case_insensitive(!case).multi_line(true).build() else {
        return Vec::new();
    };
    let found = pattern.captures_iter(text).filter(|groups| !groups[0].is_empty());
    found
        .map(|groups| {
            let mut put = String::new();
            groups.expand(with, &mut put);
            (groups.get(0).map_or(0..0, |all| all.range()), put)
        })
        .collect()
}

pub fn broken(query: &str, FindOptions { word, regex, .. }: FindOptions) -> bool {
    let pattern = if word { format!(r"\b(?:{query})\b") } else { query.to_string() };
    regex && !query.is_empty() && regex::Regex::new(&pattern).is_err()
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct FindOptions {
    pub case: bool,
    pub word: bool,
    pub regex: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FindOption {
    Case,
    Word,
    Regex,
}

impl FindOptions {
    pub fn flip(&mut self, option: FindOption) {
        let on = match option {
            FindOption::Case => &mut self.case,
            FindOption::Word => &mut self.word,
            FindOption::Regex => &mut self.regex,
        };
        *on ^= true;
    }

    pub fn is(&self, option: FindOption) -> bool {
        match option {
            FindOption::Case => self.case,
            FindOption::Word => self.word,
            FindOption::Regex => self.regex,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Swap {
    pub query: String,
    pub with: String,
    pub options: FindOptions,
}

pub fn swap_except(text: &str, swap: &Swap, skip: &[usize]) -> Option<(String, usize)> {
    let hits = replacements(text, &swap.query, &swap.with, swap.options);
    let hits: Vec<_> = hits.into_iter().filter(|(hit, _)| !skip.contains(&hit.start)).collect();
    let (mut put, mut done) = (String::with_capacity(text.len()), 0);
    for (hit, with) in &hits {
        put.push_str(&text[done..hit.start]);
        put.push_str(with);
        done = hit.end;
    }
    put.push_str(&text[done..]);
    (!hits.is_empty()).then_some((put, hits.len()))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Hit {
    pub line: usize,
    pub span: Range<usize>,
    pub at: Range<usize>,
}

pub fn hits(text: &str, swap: &Swap) -> Vec<Hit> {
    let (mut line, mut from) = (1, 0);
    let mut out = Vec::new();
    for (at, _) in replacements(text, &swap.query, "", swap.options) {
        line += text[from..at.start].matches('\n').count();
        from = at.start;
        let start = text[..at.start].rfind('\n').map_or(0, |i| i + 1);
        let end = text[at.start..].find('\n').map_or(text.len(), |i| at.start + i);
        out.push(Hit { line, span: start..end, at });
    }
    out
}

pub fn excerpt(text: &str, hit: &Hit, before: usize) -> (String, Range<usize>) {
    let ahead = text[hit.span.start..hit.at.start].trim_start();
    let cut = ahead
        .char_indices()
        .rev()
        .nth(before.saturating_sub(1))
        .filter(|_| ahead.chars().count() > before)
        .map(|(i, _)| i);
    let ahead = match cut {
        Some(i) => format!("…{}", &ahead[i..]),
        None => ahead.to_string(),
    };
    let end = hit.at.end.min(hit.span.end);
    let shown = format!("{ahead}{}", &text[hit.at.start..hit.span.end]);
    (shown, ahead.len()..ahead.len() + end - hit.at.start)
}

pub fn counts(text: &str) -> (usize, usize) {
    (text.unicode_words().count(), text.graphemes(true).filter(|g| !matches!(*g, "\n" | "\r\n")).count())
}

pub fn recount(old: &str, was: (usize, usize), new: &str) -> (usize, usize) {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    const BLOCK: usize = 4096;
    let blocks =
        a.as_chunks::<BLOCK>().0.iter().zip(b.as_chunks::<BLOCK>().0).take_while(|(x, y)| x == y).count() * BLOCK;
    let same = blocks + a[blocks..].iter().zip(&b[blocks..]).take_while(|(x, y)| x == y).count();
    let head = a[..same].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
    let (a, b) = (&a[head..], &b[head..]);
    let blocks = a.rchunks_exact(BLOCK).zip(b.rchunks_exact(BLOCK)).take_while(|(x, y)| x == y).count() * BLOCK;
    let (x, y) = (&a[..a.len() - blocks], &b[..b.len() - blocks]);
    let tail = blocks + x.iter().rev().zip(y.iter().rev()).take_while(|(x, y)| x == y).count();
    let tail = a[a.len() - tail..].iter().position(|&c| c == b'\n').map_or(0, |i| tail - i - 1);
    let (gone, come) = (counts(&old[head..old.len() - tail]), counts(&new[head..new.len() - tail]));
    (was.0 + come.0 - gone.0, was.1 + come.1 - gone.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dates::*, markdown::*};

    fn swap(query: &str, with: &str, regex: bool) -> Swap {
        Swap { query: query.into(), with: with.into(), options: FindOptions { regex, ..Default::default() } }
    }

    #[test]
    fn lists_each_match_with_its_line() {
        let text = "# Élan\n\nAn élan burns.\n\n| a | élan |\nend";
        let found = hits(text, &swap("élan", "", false));
        assert_eq!(found.iter().map(|h| h.line).collect::<Vec<_>>(), [1, 3, 5]);
        for hit in &found {
            assert_eq!(text[hit.at.clone()].to_lowercase(), "élan");
            assert!(
                hit.span.start <= hit.at.start && hit.at.end <= hit.span.end && !text[hit.span.clone()].contains('\n')
            );
        }
        assert_eq!(
            hits("a a\nb", &swap("a", "", false)).iter().map(|h| (h.line, h.span.clone())).collect::<Vec<_>>(),
            [(1, 0..3), (1, 0..3)]
        );
        assert_eq!(hits("x\nend", &swap("end", "", false))[0].span, 2..5);
        assert!(hits("abc", &swap("z", "", false)).is_empty() && hits("abc", &swap("^", "", true)).is_empty());
        let over = hits("on\ndeck", &swap("n\nd", "", true));
        assert_eq!((over[0].line, over[0].span.clone(), over[0].at.clone()), (1, 0..2, 1..4));
    }

    #[test]
    fn an_excerpt_shows_the_match_in_its_line() {
        let text = "  - a very long start of a line before the word café here";
        let hit = &hits(text, &swap("café", "", false))[0];
        let (shown, at) = excerpt(text, hit, 12);
        assert_eq!(&shown[at.clone()], "café");
        assert!(shown.starts_with('…') && shown.ends_with(" here"), "{shown}");
        assert_eq!(shown.chars().take_while(|&c| c != 'c').count(), 13, "{shown}");
        let (shown, at) = excerpt("\t\toutdoor", &hits("\t\toutdoor", &swap("door", "", false))[0], 12);
        assert_eq!((shown.as_str(), at), ("outdoor", 3..7));
        let text = "東京都の🎉とても長い文章の中に検索語があります";
        let hit = &hits(text, &swap("検索語", "", false))[0];
        let (shown, at) = excerpt(text, hit, 3);
        assert_eq!((shown.as_str(), &shown[at]), ("…の中に検索語があります", "検索語"));
        let (shown, at) = excerpt("on\ndeck", &hits("on\ndeck", &swap("n\nd", "", true))[0], 12);
        assert_eq!((shown.as_str(), at), ("on", 1..2));
    }

    #[test]
    fn replaces_all_but_the_dismissed() {
        let text = "a b a b a";
        assert_eq!(swap_except(text, &swap("a", "x", false), &[]), Some(("x b x b x".into(), 3)));
        assert_eq!(swap_except(text, &swap("a", "x", false), &[4]), Some(("x b a b x".into(), 2)));
        assert_eq!(swap_except(text, &swap("a", "x", false), &[0, 4, 8]), None);
        assert_eq!(swap_except(text, &swap("(a) (b)", "$2$1", true), &[]), Some(("ba ba a".into(), 2)));
    }

    #[test]
    fn finds_passages() {
        let text = "Élan, élan. O'ÉLAN of **élan**\nélans";
        assert_eq!(find(text, "élan", false, false).len(), 5);
        assert_eq!(find(text, "élan", true, false).len(), 3);
        assert_eq!(find(text, "élan", false, true).len(), 4);
        let bold = find(text, "**élan**", true, true);
        assert_eq!((bold.len(), bold[0].clone()), (1, text.find("**").unwrap()..text.find('\n').unwrap()));
        assert_eq!(find("aaaa", "aa", true, false), [0..2, 2..4]);
        assert!(find(text, "", false, false).is_empty() && find("", "a", false, false).is_empty());
        let found = find("İstanbul", "stan", false, false);
        assert_eq!((found.len(), found[0].clone()), (1, "İ".len().."İstan".len()));
    }

    #[test]
    fn counts_words_and_characters() {
        assert_eq!(counts(""), (0, 0));
        assert_eq!(counts("# Zoë\n\nZoë's, **café** 2 times\n"), (5, 28));
        assert_eq!(counts("👨‍👩‍👧 ok"), (1, 4));
        let texts = [
            "",
            "a",
            "one word\n",
            "one word\ntwo\n",
            "one word\r\ntwo\r\n",
            "one word\ntwo words\n",
            "one\n\ntwo\n",
            "café\nZoë's 👨‍👩‍👧\nend",
            "one word\ntwo\nthree\n",
            "x\r",
            "x\r\n",
            "\n",
            "\n\n",
            "two\n",
        ];
        for old in texts {
            for new in texts {
                assert_eq!(recount(old, counts(old), new), counts(new), "{old:?} -> {new:?}");
            }
        }
        let long: String = (0..2000).map(|i| format!("line {i} of Zoë\n")).collect();
        for at in [0, 7, long.len() / 2, long.len() - 1, long.len()] {
            let typed = format!("{}word {}", &long[..at], &long[at..]);
            assert_eq!(recount(&long, counts(&long), &typed), counts(&typed), "keystroke at {at}");
            assert_eq!(recount(&typed, counts(&typed), &long), counts(&long), "indent at {at}");
        }
        let bits = ["a", " ", "\n", "\r\n", "\r", "é", "👨‍👩‍👧", "Zoë's", "3.14", "word word\n", "", "\n\n"];
        let mut seed = 42u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let (mut text, mut known) = (String::new(), (0, 0));
        for step in 0..3000 {
            let cut = |t: &str, mut i: usize| {
                while !t.is_char_boundary(i) {
                    i -= 1;
                }
                i
            };
            let from = cut(&text, next(text.len() + 1));
            let to = cut(&text, (from + next(6)).min(text.len())).max(from);
            let fresh = format!("{}{}{}", &text[..from], bits[next(bits.len())], &text[to..]);
            known = recount(&text, known, &fresh);
            assert_eq!(known, counts(&fresh), "edit {step}: {text:?} -> {fresh:?}");
            text = fresh;
        }
    }

    #[test]
    fn finds_links() {
        let l = links("see [[My note|alias]] and #project/x on https://a.b/c).");
        assert_eq!(l[0].1, Link::Wiki("My note".into()));
        assert_eq!(l[1].1, Link::Tag("project/x".into()));
        assert_eq!(l[2].1, Link::Url("https://a.b/c".into()));
        assert!(links("a#b and #123").is_empty());
        let (dune, emma) =
            ("---\nauthor: Herbert\nnote: 9\ntags: [sf, café]\n---\n# Dune", "---\nnote: 10\nread: maybe\n---\n");
        assert_eq!(front_keys(dune), ["author", "note", "tags"]);
        let (keys, rows) = list_table(&[dune, emma, "# No front matter"]);
        assert_eq!(keys, ["author", "note", "tags", "read"]);
        assert_eq!(rows, [vec!["Herbert", "9", "sf, café", ""], vec!["", "10", "", "maybe"], vec![""; 4]]);
        use std::cmp::Ordering::{Greater, Less};
        assert_eq!(
            (cell_order("9", "10"), cell_order("b", "A"), cell_order("", "z"), cell_order("1,5", "1.25")),
            (Less, Greater, Greater, Greater)
        );
        let put = |query: &str, with: &str, word, regex| {
            replacements("An aunt, an uncle.\nan ant", query, with, FindOptions { word, regex, ..Default::default() })
        };
        assert_eq!(
            put("an", "my", true, false),
            [(0..2, "my".to_string()), (9..11, "my".into()), (19..21, "my".into())]
        );
        assert_eq!(
            put(r"an (\w+)", "$1 (an)", false, true),
            [(0..7, "aunt (an)".to_string()), (9..17, "uncle (an)".into()), (19..25, "ant (an)".into())]
        );
        assert_eq!(put("^an", "x", false, true).len(), 2);
        assert_eq!(put("un|nt", "", true, true), []);
        assert!(put("(", "", false, true).is_empty() && put("x*", "", false, true).is_empty());
        assert_eq!(
            replacements("A a", "a", "b", FindOptions { case: true, regex: true, ..Default::default() }),
            [(2..3, "b".to_string())]
        );
        let opts = |word, regex| FindOptions { word, regex, ..Default::default() };
        assert!(
            broken("(", opts(false, true))
                && broken("[a", opts(true, true))
                && !broken("a*", opts(false, true))
                && !broken("(", opts(false, false))
                && !broken("", opts(false, true))
        );
        assert_eq!(put("an", "anan", true, false).len(), 3);
        assert_eq!(put("an", "${1}x", true, true)[0].1, "x");
        let all =
            Swap { query: "an".into(), with: "my".into(), options: FindOptions { word: true, ..Default::default() } };
        assert_eq!(swap_except("An aunt, an uncle.", &all, &[]), Some(("my aunt, my uncle.".into(), 2)));
        assert_eq!(swap_except("none", &all, &[]), None);
        let grid = |rows: &[&[&str]]| {
            rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>()
        };
        let rows =
            grid(&[&["Name", "", "Café"], &["---", "---", "---"], &["Zoë", "", "1"], &["Zoë", "", "2"], &["", "", ""]]);
        let (names, cols) = scopes(&rows);
        let written = |list: &[Scope]| list.iter().map(Scope::written).collect::<Vec<_>>();
        assert_eq!(written(&names), ["Row \"Name\"", "Row \"Zoë\" (1)", "Row \"Zoë\" (2)", "Row 4"]);
        assert_eq!(written(&cols), ["Column \"Name\"", "Column 2", "Column \"Café\""]);
        for text in ["", "a", "Zoë", "a\" (", "日本 😀", " x ", "\\|", "[[x]]", "(1)", "3"] {
            for nth in [None, Some(1), Some(12)] {
                for scope in [Scope::Row(Label::Text(text.into(), nth)), Scope::Column(Label::Text(text.into(), nth))] {
                    let line = format!("{}tail: x", scope.opening().trim_start_matches("{>>"));
                    assert_eq!(Scope::parse(&line), Some((scope.clone(), "tail: x")), "{text:?} {nth:?}");
                    assert_eq!(scope.said(&line), Some("tail: x"));
                }
            }
        }
        for place in [Scope::Row(Label::Place(3)), Scope::Column(Label::Place(120)), Scope::Table] {
            let line = format!("{}x", place.opening().trim_start_matches("{>>"));
            assert_eq!(Scope::parse(&line), Some((place.clone(), "x")), "{place}");
        }
        let old = (names.clone(), cols.clone());
        let after = grid(&[&["Name", "", "Café"], &["---", "---", "---"], &["Zoë", "", "2"], &["", "", ""]]);
        let new = scopes(&after);
        let lines = [
            "{>>Row \"Zoë\" (1): a<<}",
            "{>>Row \"Zoë\" (2): b<<}",
            "{>>Column 2: c<<}",
            "{>>Table: d<<}",
            "{>>free<<}",
            "  {>>Row 4: e<<}",
        ];
        let moved = [Some(0), None, Some(1), Some(2)];
        let kept = [Some(0), Some(1), Some(2)];
        assert_eq!(
            retarget(&lines, &old, &new, (&moved, &kept), false),
            [
                None,
                Some("{>>Row \"Zoë\": b<<}".to_string()),
                Some(lines[2].to_string()),
                Some(lines[3].to_string()),
                Some(lines[4].to_string()),
                Some("  {>>Row 3: e<<}".to_string())
            ]
        );
        assert_eq!(
            retarget(&lines, &old, &new, (&[None; 4], &[None; 3]), true),
            [None, None, None, None, Some(lines[4].to_string()), None]
        );
        let line = "my {==big **bold**==}{>>café now<<} is {==four==}{>><<} {==solo==}";
        assert_eq!(comments(line), [(3..36, 6..18, 24..33), (40..56, 43..47, 53..53)]);
        let note = format!("# T\n{line}\n```\n{line}\n```");
        let found: Vec<_> = all_comments(&note).into_iter().map(|n| (n.noted, n.said, n.at, n.inside)).collect();
        assert_eq!(found, [("big **bold**", "café now", 7, 28), ("four", "", 44, 57)]);
        assert_eq!(comments("a {>>solo<<} b {==x==}{>>y<<}"), [(2..12, 2..2, 5..9), (15..29, 18..19, 25..26)]);
        assert_eq!(comments("{>>not done"), []);
        let table = "| a | b |\n| - | - |\n| {==x==}{>>1<<} | y |\n| u | {==v==}{>>2<<} |\n\n{>>Row \"x\" (2): three<<}\n\n{>>Column 2: four<<}\n\n{>>Table: five<<}\n\n{>>free<<}";
        let scopes: Vec<_> = all_comments(table).into_iter().map(|n| (n.scope, n.said)).collect();
        let scopes: Vec<_> = scopes.into_iter().map(|(scope, said)| (scope.map(|s| s.to_string()), said)).collect();
        assert_eq!(
            scopes,
            [("Cell A1", "1"), ("Cell B2", "2"), ("Row x (2)", "three"), ("Column 2", "four"), ("Table", "five")]
                .map(|(s, w)| (Some(s.to_string()), w))
                .into_iter()
                .chain([(None, "free")])
                .collect::<Vec<_>>()
        );
        assert_eq!(Scope::parse("Row \"a\": b\": c"), Some((Scope::Row(Label::Text("a".into(), None)), "b\": c")));
        assert_eq!(Scope::parse("Column \"\": x"), Some((Scope::Column(Label::Text("".into(), None)), "x")));
        assert_eq!((Scope::parse("Row x: y"), Scope::parse("Rowing: y"), Scope::parse("Table:x")), (None, None, None));
        let commented = comment_on("a b", "x|y");
        assert_eq!(comments(&commented), [(0..commented.len(), 3..6, 12..15)]);
        assert_eq!(comments(&comment_on("a", "")).len(), 1);
        assert_eq!(
            (column_letters(0), column_letters(25), column_letters(26), column_letters(701), column_letters(702)),
            ("A".into(), "Z".into(), "AA".into(), "ZZ".into(), "AAA".into())
        );
        let mut flags = vec![0u16; line.len()];
        inline(line, 0, &mut flags);
        assert!(flags[3..6].iter().all(|f| *f == DIM) && flags[6] == 0 && flags[12] == BOLD);
        assert!(
            flags[18..24].iter().all(|f| *f == DIM)
                && flags[24..33].iter().all(|f| *f == DIM | ITALIC | QUIET)
                && flags[36] == 0
        );
        let today = (2026, 10, 9);
        assert_eq!(
            (day_number((1970, 1, 1)), day_number((2000, 3, 1)), day_of(day_number((2024, 2, 29)))),
            (0, 11_017, (2024, 2, 29))
        );
        assert_eq!(day_of(day_number((2026, 12, 31)) + 1), (2027, 1, 1));
        assert_eq!((month(2026, 10, true), month(2026, 10, false), month(2024, 2, true)), ((3, 31), (4, 31), (3, 29)));
        assert_eq!(
            (add_months((2026, 1, 31), 1), add_months((2026, 12, 5), 1), add_months((2026, 1, 5), -1)),
            ((2026, 2, 28), (2027, 1, 5), (2025, 12, 5))
        );
        let found = |q: &str| dates(q, today).into_iter().map(|(en, _, date)| (en, date)).collect::<Vec<_>>();
        assert_eq!(found("").len(), 10);
        assert_eq!(found("dem"), [("tomorrow", (2026, 10, 10))]);
        assert_eq!(found("Aujourd’"), [("today", today)]);
        assert_eq!(found("yes"), [("yesterday", (2026, 10, 8))]);
        assert_eq!(found("friday"), [("friday", (2026, 10, 16))]);
        assert_eq!(found("mon"), [("monday", (2026, 10, 12))]);
        assert_eq!(found("t").len(), 4);
        assert_eq!(found("2026-11-02"), [("", (2026, 11, 2))]);
        assert!(found("2026-02-30").is_empty() && found("2026-1-2").is_empty() && found("zz").is_empty());
        let l = links("read [my doc](https://a.b/c#d) or ![img](https://a.b/i.png)");
        assert_eq!(l[0], (5..30, Link::Url("https://a.b/c#d".into())));
        assert_eq!(l[1], (41..58, Link::Url("https://a.b/i.png".into())));
        assert_eq!(l.len(), 2);
        let file = |at, to: &str| (at, Link::File(to.into()));
        assert_eq!(
            links("[x](our%20chapter.md#é) [y]( ) [a [b](c)"),
            [file(0..24, "our chapter.md#é"), file(35..41, "c")]
        );
        assert_eq!(links("[[#Title]] [z](zotero://a)"), [(0..10, Link::Wiki("#Title".into()))]);
        assert_eq!(web_link("[my doc](mailto:a@b.c) after"), Some((1..7, 9..21)));
        assert!(is_url("https://a.b") && !is_url("https://") && !is_url("https://a b") && !is_url("a.b"));
        let mut flags = vec![0u16; 31];
        inline("read [my doc](https://a.b/c#d).", 0, &mut flags);
        assert!(
            flags[5] == DIM
                && flags[6..12].iter().all(|f| *f == LINK)
                && flags[12..14] == [DIM; 2]
                && flags[14..29].iter().all(|f| *f == DIM | QUIET)
                && flags[29] == DIM
                && flags[30] == 0
        );
        assert_eq!(index("```\n#b [[z]]").1, ["z"]);
        let (tags, wikis) = index("#A\n```\n#b [[z]]\n```\n#a #c [[X]] [[x|alias]] [[Y]]");
        assert_eq!(tags, vec!["a", "c"]);
        assert_eq!(wikis, vec!["x", "y"]);
    }
}
