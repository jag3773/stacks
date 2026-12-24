//! Files from anywhere: broken, cut, huge, in another encoding. The good records are kept and the bad ones
//! named with their line; nothing panics, and the time stays in proportion to the size.

use std::time::{Duration, Instant};

use library::importers::{
    Importer, Parsed,
    bibtex::{Bibtex, decode_latex, parse_bibtex},
    csljson::{CslJson, parse_csl_json},
    ris::{Ris, parse_ris},
};
use library::zotero::Zotero;
use logic::lang::in_english;

fn keys(parsed: &Parsed) -> Vec<&str> {
    parsed.records.iter().map(|r| r.citekey.as_deref().unwrap_or("-")).collect()
}

fn problems(parsed: &Parsed) -> Vec<String> {
    parsed.diagnostics.iter().map(|d| format!("{}: {}", d.record, d.problem)).collect()
}

/// Generous for a debug build on a busy machine, and far below what a quadratic reading would take.
fn in_time<T>(work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = work();
    assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
    out
}

#[test]
fn an_older_encoding_is_read_and_said() {
    let bib = b"@book{a2000, title = {Caf\xe9 \x96 cr\xe8me}}\n@book{b2000, title = {Caf\xc3\xa9}}";
    let read = in_english(|| Bibtex.parse(bib)).unwrap();
    assert_eq!(read.records[0].data.title, "Café – crème");
    assert_eq!(read.records[1].data.title, "Café", "the part in UTF-8 stays right");
    assert_eq!(problems(&read), ["file: not all UTF-8; bytes read as Windows-1252: 3. Check the accents"]);

    let text = "TY  - BOOK\r\nTI  - Čapek\r\nER  - \r\n";
    let little: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let big: Vec<u8> = [0xfe, 0xff].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect();
    for bytes in [little, big] {
        assert_eq!(library::importers::detect(&bytes, "x.txt").unwrap().name(), "RIS");
        assert_eq!(Ris.parse(&bytes).unwrap().records[0].data.title, "Čapek");
    }
}

#[test]
fn every_line_end_and_a_byte_order_mark_are_read() {
    let bib = "\u{feff}@book{a,\n title = {A}\n}\n@book{broken,\n title = {B\n@book{c,\n title = {C}\n}\n";
    let ris = "\u{feff}TY  - BOOK\nTI  - A\nER  - \nTY  - BOOK\nTI  - C\nER  - \n";
    for end in ["\n", "\r\n", "\r"] {
        let bib = bib.replace('\n', end);
        assert_eq!(library::importers::detect(bib.as_bytes(), "x.txt").unwrap().name(), "BibTeX");
        let read = in_english(|| Bibtex.parse(bib.as_bytes())).unwrap();
        assert_eq!(keys(&read), ["a", "c"], "{end:?}");
        assert_eq!(problems(&read), ["@book on line 4: a brace opened on line 5 isn't closed; skipped"]);
        let ris = ris.replace('\n', end);
        assert_eq!(library::importers::detect(ris.as_bytes(), "x.txt").unwrap().name(), "RIS");
        assert_eq!(Ris.parse(ris.as_bytes()).unwrap().records.len(), 2);
    }
}

#[test]
fn broken_json_keeps_the_records_that_can_be_read() {
    let item =
        |id: &str| format!("  {{\n    \"id\": \"{id}\",\n    \"type\": \"book\",\n    \"title\": \"T {id}\"\n  }}");
    let list = |items: &[String]| format!("[\n{}\n]", items.join(",\n"));
    let read = |text: &str| in_english(|| parse_csl_json(text)).unwrap();

    // Not JSON inside: the item ends all the same.
    let bad = item("b").replace("\"book\"", "book");
    let r = read(&list(&[item("a"), bad, item("c")]));
    assert_eq!(keys(&r), ["a", "c"]);
    assert_eq!(problems(&r), ["line 7: not valid JSON; skipped"]);

    // A brace that is missing, and a quote.
    let names = "  {\n    \"id\": \"b\",\n    \"author\": [\n  {\"family\": \"Doe\"},\n  {\"family\": \"Roe\"}\n    ],";
    for open in [names.to_string(), item("b").replace("\n  }", ""), item("b").replace("T b\"", "T b")] {
        let r = read(&list(&[item("a"), open, item("c"), item("d")]));
        assert_eq!(keys(&r), ["a", "c", "d"]);
        assert_eq!(problems(&r).len(), 1);
        assert!(problems(&r)[0].starts_with("line 7: "), "{:?}", problems(&r));
    }

    // Cut short.
    let cut = list(&[item("a"), item("b")]);
    let r = read(&cut[..cut.len() - 20]);
    assert_eq!(keys(&r), ["a"]);
    assert_eq!(
        problems(&r),
        ["line 7: the record isn't closed; skipped", "line 7: nothing after this line could be read"]
    );
    // On one line, nothing tells where the next record starts.
    let r = read(r#"[{"id": "a", "type": "book", "title": "T"}, {"id": "b", "title": {"x": 1}, {"id": "c"}]"#);
    assert_eq!(keys(&r), ["a"]);
    for junk in ["[}", "[]]", "[}}}}", "[{]", "[,,,", "[\"", "[\\"] {
        let _ = parse_csl_json(junk);
    }
}

#[test]
fn half_a_character_does_not_refuse_the_file() {
    let r =
        parse_csl_json(r#"[{"id": "a", "type": "book", "title": "x \ud83d y \ud83d\ude00 \\ud83d \u00e9"}]"#).unwrap();
    assert_eq!(r.records[0].data.title, "x \u{fffd} y 😀 \\ud83d é");
}

#[test]
fn an_export_of_zotero_that_is_cut_is_refused_and_a_broken_item_is_named() {
    let whole = include_str!("fixtures/importers/zotero.json");
    in_english(|| {
        let refused = |text: &str| Zotero.parse(text.as_bytes()).unwrap_err().to_string();
        assert!(refused(&whole[..whole.len() - 30]).starts_with("Not valid JSON"));
        for other in ["[]", "{}", r#"{"items": 3}"#, r#"{"items": [{"id": "x"}]}"#] {
            assert!(refused(other).starts_with("Not a Better BibTeX JSON export"), "{other}");
        }
    });
    let odd = r#"{"collections": [1], "items": [3, {"key": "AAAAAAA1", "itemType": "book", "creators": {}, "tags": [1, "x"],
        "attachments": [null, {"path": 3}], "notes": "n", "title": ["T"], "itemID": "1"}, {"itemType": "book"}]}"#;
    let read = in_english(|| Zotero.parse(odd.as_bytes())).unwrap();
    assert_eq!(read.records.len(), 1);
    assert_eq!(
        problems(&read),
        ["record 1: no Zotero key or type; skipped", "record 3: no Zotero key or type; skipped"]
    );
}

#[test]
fn macros_that_double_do_not_fill_the_memory() {
    let mut bib = String::from("@string{m0 = \"0123456789\"}\n");
    for i in 1..60 {
        bib.push_str(&format!("@string{{m{i} = m{0} # m{0}}}\n", i - 1));
    }
    bib.push_str("@book{big, title = m59}\n@book{good, title = {T}}\n");
    let read = in_time(|| parse_bibtex(&bib));
    assert!(keys(&read).contains(&"good"));
    assert!(read.records.iter().all(|r| r.data.title.len() < 1 << 20));
}

#[test]
fn nesting_without_end_ends_nothing() {
    for deep in [r"\emph{".repeat(200_000), r"\'{".repeat(200_000), "{".repeat(200_000)] {
        in_time(|| decode_latex(&format!("{deep}x")));
        in_time(|| parse_bibtex(&format!("@book{{a, title = {deep}")));
        in_time(|| parse_bibtex(&format!("@book{{a, title = {{{deep}}}, author = \"{deep}\"}}")));
    }
    let _ = in_time(|| parse_csl_json(&"[".repeat(200_000)));
    let _ = in_time(|| parse_csl_json(&"[{\"a\":".repeat(100_000)));
}

#[test]
fn reading_stays_linear_on_what_is_never_closed() {
    let n = 40_000;
    for text in [
        "@book{a, title = {\n".repeat(n),
        // The escape of a line end does not hide the entry after it.
        "@book{a, title = {\\\n".repeat(n),
        "@book{a, title = \"\n".repeat(n),
        "@book{a, title =\n".repeat(n),
        "@book{a\n".repeat(n),
        "@comment(\n".repeat(n),
        "@string{\n".repeat(n),
        "@".repeat(n * 10),
        format!("@book{{a, author = {{{}x}}}}", " ".repeat(n * 10)),
        format!("@book{{a, keywords = {{{}}}}}", (0..n).map(|i| format!("k{i}, ")).collect::<String>()),
        format!("@book{{a, {}}}", (0..n).map(|i| format!("f{i} = 1, ")).collect::<String>()),
    ] {
        in_time(|| parse_bibtex(&text));
    }
    in_time(|| parse_ris(&"TY  - BOOK\nKW  - a\nx\n".repeat(n)));
    in_time(|| parse_ris(&format!("TY  - BOOK\nAB  - a\n{}", "more\n".repeat(n * 5))));
    let _ = in_time(|| CslJson.parse("[\n{\"id\": \"a\"},\n".repeat(n).as_bytes()));
    let _ = in_time(|| CslJson.parse(format!("[\n{}", "{\"id\": \"a\"\n".repeat(n)).as_bytes()));
}

/// Every cut of the fixtures, and bytes changed here and there: an answer each time.
#[test]
fn damaged_files_never_panic() {
    let files: [(&dyn Importer, &[u8]); 5] = [
        (&Bibtex, include_bytes!("fixtures/importers/library.bib")),
        (&Bibtex, include_bytes!("fixtures/importers/small.bib")),
        (&Ris, include_bytes!("fixtures/importers/library.ris")),
        (&CslJson, include_bytes!("fixtures/importers/library.csl.json")),
        (&Zotero, include_bytes!("fixtures/importers/zotero.json")),
    ];
    let mut seed = 7u32;
    for (importer, file) in files {
        for end in 0..file.len() {
            let _ = importer.parse(&file[..end]);
        }
        for _ in 0..500 {
            let mut bytes = file.to_vec();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let at = (seed >> 8) as usize % bytes.len();
                bytes[at] = b"{}\"\\@#,=\n\r[]:\xe9\xf0 "[(seed >> 4) as usize % 16];
            }
            let _ = importer.parse(&bytes);
            library::importers::detect(&bytes, "x");
        }
    }
}
