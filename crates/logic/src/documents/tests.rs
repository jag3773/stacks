use super::*;

fn any() -> FindOptions {
    FindOptions::default()
}

fn search(pages: &[&str], query: &str, options: FindOptions) -> Vec<(usize, String, String)> {
    let Some(wanted) = Wanted::new(query, options) else { return Vec::new() };
    let (mut out, mut from) = (Vec::new(), 0);
    for (i, text) in pages.iter().enumerate() {
        let next = beyond(pages[i + 1..].iter().copied());
        let (found, over) = wanted.find(&Page { number: Some(i + 1), text: text.to_string() }, &next, from, usize::MAX);
        let index = indexed(text, &next);
        let listed = wanted.grams().iter().all(|gram| index.contains(gram.as_str()));
        assert!(listed || found.is_empty(), "{query:?} is in {text:?}, which the index leaves out: {index:?}");
        from = over;
        out.extend(found.into_iter().map(|p| (p.page.unwrap(), p.text[p.at].to_string(), p.text)));
    }
    out
}

fn has(text: &str, query: &str) -> bool {
    !search(&[text], query, any()).is_empty()
}

#[test]
fn a_phrase_is_found_across_lines_and_pages() {
    for text in ["a.b (c)", "a.b\n(c)", "A.B  \n\n (C)"] {
        assert!(has(text, "  a.b  (c)  "), "{text:?}");
    }
    assert!(!has("axb (c)", "a.b (c)"), "a dot is a dot");
    assert!(!has("a.b(c)", "a.b (c)"), "words still need a gap");
    let pages = ["about the covenant of\n", "\n", "\n", "grace and how\n"];
    assert_eq!(
        search(&pages, "covenant of grace", any()),
        [(1, "covenant of grace".into(), "about the covenant of grace and how".into())],
        "on the page where it starts, once"
    );
}

#[test]
fn quotes_are_straight_or_curly() {
    for text in ["it's \"true\"", "it’s “true”", "it‘s ”true“"] {
        assert!(has(text, "it's \"true\"") && has(text, "it’s “true”"), "{text}");
    }
}

#[test]
fn a_word_cut_at_the_end_of_a_line_is_found() {
    for hyphen in HYPHENS {
        assert!(has(&format!("wasted an inter{hyphen}\nview because"), "interview"), "{hyphen:?}");
        assert!(has(&format!("inter{hyphen}  \n\n view"), "interview"), "{hyphen:?}");
        let over = format!("wasted an inter{hyphen}\n");
        assert_eq!(search(&[&over, "view"], "an interview", any()).len(), 1, "{hyphen:?} across a page");
    }
    assert!(has("an inter\u{ad}view", "interview"), "one that does not show");
    assert!(!has("inter–\nview", "interview"), "a dash");
    assert!(!has("inter\nview", "interview"), "no hyphen");
    assert!(!has("inter- view", "interview"), "a hyphen in a line is a hyphen");
}

#[test]
fn a_hyphen_typed_is_found_at_the_end_of_a_line() {
    assert!(has("well-known", "well-known") && has("a well\u{2010}\nknown b", "a well-known b"));
    assert!(!has("wellknown", "well-known"));
    assert!(has("wasted an\ninter\u{ad}\nview", "wasted an interview"));
}

#[test]
fn a_passage_is_one_line() {
    let found =
        search(&["as set out by the postmodern psycho\u{ad}\nanalyst of that school.\n"], "psychoanalyst", any());
    assert_eq!(found[0].1.replace(SOFT, ""), "psychoanalyst");
    assert_eq!(found[0].2, "as set out by the postmodern psycho\u{ad}analyst of that school.");
    let found = search(&["essentially wasted an\ninterview by arguing my own thesis.\n"], "wasted an interview", any());
    assert_eq!(found[0].1, "wasted an interview");
    assert_eq!(found[0].2, "essentially wasted an interview by arguing my own thesis.");
}

#[test]
fn each_place_has_its_line_and_its_page() {
    let pages = ["the covenant\na covenant again\n", "covenant on the next page\n"];
    let found = search(&pages, "covenant", any());
    let found: Vec<(usize, &str)> = found.iter().map(|(page, _, text)| (*page, text.as_str())).collect();
    assert_eq!(found, [(1, "the covenant"), (1, "a covenant again"), (2, "covenant on the next page")]);
    let found = search(&["one hit and wasted an\ninterview here\nanother hit\n"], "hit", any());
    assert_eq!(found.iter().map(|f| f.2.as_str()).collect::<Vec<_>>(), ["one hit and wasted an", "another hit"]);
}

#[test]
fn greek_and_hebrew_are_found() {
    assert_eq!(search(&["ἐν ἀρχῇ ἦν ὁ λόγος καὶ ὁ λόγος\n"], "λόγος", any()).len(), 2);
    assert!(has("ΛΟΓΟΣ", "λογος") && has("λογος", "ΛΟΓΟΣ"), "the two small sigmas");
    let apart: String = "ἐν ἀρχῇ".nfd().collect();
    assert!(apart != "ἐν ἀρχῇ" && has(&clean(&apart), "ἐν ἀρχῇ") && has("ἐν ἀρχῇ", &apart));
    assert!(has("בְּרֵאשִׁית בָּרָא אֱלֹהִים".nfc().collect::<String>().as_str(), "בָּרָא"));
}

#[test]
fn a_phrase_of_a_script_without_spaces_is_found_across_lines() {
    for (pages, query) in [
        (&["起初神创\n造天地\n"][..], "神创造天地"),
        (&["起初神创\n", "造天地\n"], "神创造天地"),
        (&["はじめに神は天\nと地とを創造\n"], "神は天と地"),
        (&["ในปฐมกาล\nพระเจ้า"], "ปฐมกาลพระเจ้า"),
        (&["神创 \n造天地"], "神创 造天地"),
    ] {
        assert_eq!(search(pages, query, any()).len(), 1, "{query}");
    }
    let found = search(&["起初神创\n造天地\n"], "神创造天地", any());
    assert_eq!((found[0].1.as_str(), found[0].2.as_str()), ("神创造天地", "起初神创造天地"));
    assert!(!has("well\nknown", "wellknown") && !has("神 创", "神创"), "a space is one elsewhere");
}

#[test]
fn many_lines_that_end_with_a_hyphen_cost_no_more() {
    for line in ["- \n", "a-\n", "漢-\n", "\u{ad}\n"] {
        let text = line.repeat(50_000);
        assert!(indexed(&text, "").len() <= text.len() * 3, "{line:?}");
    }
}

#[test]
fn enough_is_read_of_the_next_pages() {
    for page in ["漢".repeat(600), format!("1{}", "漢".repeat(600)), format!("12{}", "ב".repeat(900))] {
        assert!(is_full(&beyond([page.as_str()])), "{}", page.len());
    }
}

#[test]
fn what_follows_is_the_same_from_either_end() {
    let long = "漢".repeat(700);
    let blank = " \n".repeat(2_000);
    for pages in [
        &["of", " \n", "", "\n grace"][..],
        &["of", " \n", &long, "grace"],
        &["a", &blank, "grace", &blank, &long],
        &["", "", " "],
    ] {
        let mut after = String::new();
        for (i, page) in pages.iter().enumerate().rev() {
            let forward = beyond(pages[i + 1..].iter().copied());
            assert!(after.trim_start().starts_with(&forward), "{i}");
            assert_eq!(is_full(after.trim_start()), is_full(&forward), "{i}");
            after = carried(page, &after);
            assert!(after.len() <= 2 * BEYOND);
        }
    }
}

#[test]
fn a_passage_shows_a_part_of_a_long_line() {
    let line = format!("{} keeper {}", "é ".repeat(5_000), "漢".repeat(5_000));
    let found = search(&[&line], "keeper", any());
    assert!(found[0].1 == "keeper" && found[0].2.len() <= 2 * AROUND + 6, "{}", found[0].2.len());
    let regex = FindOptions { regex: true, ..any() };
    let found = search(&[&line], "k.*", regex);
    assert!(found[0].1.starts_with("keeper 漢") && found[0].2.len() <= 3 * AROUND);
}

#[test]
fn no_more_is_found_than_asked() {
    let wanted = Wanted::new("a", any()).unwrap();
    let page = Page { number: None, text: "a".repeat(50) };
    assert_eq!([0, 7, 90].map(|most| wanted.find(&page, "", 0, most).0.len()), [0, 7, 50]);
}

#[test]
fn the_settings_of_the_search_hold() {
    let case = FindOptions { case: true, ..any() };
    assert!(search(&["Covenant"], "covenant", case).is_empty() && has("Covenant", "covenant"));
    let word = FindOptions { word: true, ..any() };
    assert!(search(&["an interview"], "view", word).is_empty() && has("an interview", "view"));
    assert_eq!(search(&["an inter-\nview here"], "interview", word).len(), 1);
    let regex = FindOptions { regex: true, ..any() };
    assert_eq!(search(&["cov.nant\ncovenant covxnant\n"], "cov[e.]nant", regex).len(), 2);
    assert!(search(&["abc"], "x*", regex).is_empty(), "a place of no length is none");
    assert!(Wanted::new("(", regex).is_none() && Wanted::new("  ", any()).is_none());
    assert!(Wanted::new("(", any()).is_some());
}

#[test]
fn a_search_pasted_with_control_characters_is_one() {
    let wanted = Wanted::new("the\0covenant", any()).unwrap();
    assert!(wanted.grams().iter().all(|gram| !gram.contains(char::is_control)));
    assert!(has("the covenant", "the\0covenant"));
}

#[test]
fn a_text_is_cleaned_before_it_is_kept() {
    assert_eq!(clean("o\u{fb03}ce\r\nﬁn\u{0}e\u{301}"), "office\nfin é");
}

#[test]
fn the_index_never_hides_a_page() {
    let bits = [
        "a", "b", "é", "É", "ς", "Σ", "ß", "ſ", "K", "İ", "'", "’", "\"", "“", "-", "‐", "\u{2011}", "\u{ad}", "–",
        " ", " ", "\n", "-\n", "\u{ad}\n", "‐ \n ", ".", "(", "ב", "ּ", "漢", "字", "字\n", "漢-\n", "か", "ก", "。",
        "1", "\u{a0}", "ŉ", "µ",
    ];
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut found = 0;
    for _ in 0..8_000 {
        let mut made = |longest: usize| -> String { (0..1 + next(longest)).map(|_| bits[next(bits.len())]).collect() };
        let pages = [made(14), made(6), made(14)];
        let whole: Vec<char> = pages.concat().chars().collect();
        let from = next(whole.len());
        let query: String = whole[from..(from + 3 + next(8)).min(whole.len())].iter().collect();
        let query = if next(2) == 0 { query.replace(['\n', '\u{ad}'], "") } else { query };
        found += search(&pages.each_ref().map(String::as_str), &query, any()).len();
    }
    assert!(found > 1_500, "{found}");
}

#[test]
fn a_ligature_pasted_from_a_document_finds_what_it_came_from() {
    for (page, pasted, letters) in [
        ("the o\u{fb03}ce door", "o\u{fb03}ce", "office"),
        ("a \u{fb01}rst \u{fb02}ood", "\u{fb01}rst \u{fb02}ood", "first flood"),
        ("co\u{fb00}ee, ba\u{fb04}ed", "co\u{fb00}ee, ba\u{fb04}ed", "coffee, baffled"),
        ("the la\u{fb06} and la\u{fb05}", "la\u{fb06} and la\u{fb05}", "last and last"),
    ] {
        let page = clean(page);
        assert!(has(&page, letters), "{letters}");
        assert!(has(&page, pasted), "{pasted:?} in {page:?}");
        let grams = |query| Wanted::new(query, any()).unwrap().grams().to_vec();
        assert_eq!(grams(pasted), grams(letters), "{pasted:?}");
    }
    assert!(has("the of-\nfice", "o\u{fb03}ce"), "cut at the end of a line");
    let word = FindOptions { word: true, case: true, ..any() };
    assert_eq!(search(&[&clean("o\u{fb03}ce")], "o\u{fb03}ce", word).len(), 1);
}
