//! Filters: which rows they keep, and which expressions they say they do not know.

use std::cmp::Ordering;

use logic::{
    base::{BaseFilter, RowFacts, evaluate, sort_order, unsupported},
    front::{PropertyValue, properties},
    path::VaultPath,
};

struct Note {
    path: VaultPath,
    front: String,
    tags: Vec<String>,
}

impl RowFacts for Note {
    fn property(&self, name: &str) -> Option<PropertyValue> {
        properties(&self.front).into_iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
    fn path(&self) -> &VaultPath {
        &self.path
    }
    fn tags(&self) -> Vec<String> {
        self.tags.clone()
    }
}

fn note(path: &str, yaml: &str) -> Note {
    Note { path: VaultPath::new(path).unwrap(), front: format!("---\n{yaml}\n---\n"), tags: vec![] }
}

fn expr(s: &str) -> BaseFilter {
    BaseFilter::Expr(s.into())
}

/// Whether a note with these properties passes the expression, which must be one we know.
fn keeps(yaml: &str, filter: &str) -> bool {
    assert_eq!(unsupported(&expr(filter)), Vec::<String>::new(), "{filter}");
    evaluate(&expr(filter), &note("Refs/a.md", yaml))
}

#[test]
fn in_folder_filter_limits_rows() {
    let paths = ["Refs/a.md", "Refs/deep/b.md", "Refs2/c.md", "d.md"];
    let kept =
        |filter: &str| -> Vec<&str> { paths.into_iter().filter(|p| evaluate(&expr(filter), &note(p, ""))).collect() };
    assert_eq!(kept(r#"file.inFolder("Refs")"#), ["Refs/a.md", "Refs/deep/b.md"]);
    assert_eq!(kept(r#"file.inFolder("Refs/deep/")"#), ["Refs/deep/b.md"]);
    assert_eq!(kept(r#"!file.inFolder("Refs")"#), ["Refs2/c.md", "d.md"]);
    assert_eq!(kept(r#"file.inFolder("/")"#), paths);
}

#[test]
fn property_equals_filter() {
    assert!(keeps("status: queued", r#"status == "queued""#));
    assert!(keeps("status: queued", "note.status == 'queued'"));
    assert!(keeps("Reading status: queued", r#"note["Reading status"] == "queued""#));
    assert!(!keeps("status: Queued", r#"status == "queued""#), "case counts");
    assert!(keeps("done: true", "done == true") && !keeps("done: false", "done == true"));
    assert!(keeps("year: 2020", "year == 2020") && keeps("temp: -3.5", "temp == -3.5"));
    assert!(keeps("isbn: 0306406152", "isbn == 306406152"), "digits kept as text still equal their number");
    assert!(keeps("a: x", r#"a != "y""#) && !keeps("a: x", r#"a != "x""#));
}

#[test]
fn a_missing_property_equals_nothing() {
    assert!(!keeps("a: 1", r#"status == """#) && !keeps("status:", r#"status == """#));
    assert!(keeps("a: 1", r#"status != "done""#), "a note without a status is not done");
    assert!(!keeps("a: 1", "year > 0") && !keeps("a: 1", "year <= 0"));
}

#[test]
fn a_list_equals_no_text_but_contains_its_items() {
    let yaml = "authors: [\"[[Ada]]\"]\nyears: [2020, 2021]\ntitle: Notes on Engines";
    assert!(!keeps(yaml, r#"authors == "[[Ada]]""#) && keeps(yaml, r#"authors != "[[Ada]]""#));
    assert!(keeps(yaml, r#"authors.contains("[[Ada]]")"#) && !keeps(yaml, r#"authors.contains("Ada")"#));
    assert!(keeps(yaml, "years.contains(2021)") && !keeps(yaml, "years.contains(20)"));
    assert!(keeps(yaml, r#"title.contains("Engine")"#) && !keeps(yaml, r#"title.contains("engine")"#));
    assert!(!keeps(yaml, r#"other.contains("x")"#));
}

#[test]
fn numbers_and_dates_are_ordered() {
    assert!(keeps("year: 2020", "year >= 2020 && year <= 2020 && year < 2021 && year > 999"));
    assert!(!keeps("year: 2020", "year > 2020"));
    let read = "read: 2026-03-02";
    assert!(keeps(read, r#"read > date("2026-02-28")"#) && keeps(read, r#"read < "2026-03-02 08:00""#));
    assert!(
        keeps(read, r#"read == date("2026-03-02")"#) && keeps("read: 2026-03-02T08:00:00", r#"read > "2026-03-02""#)
    );
    assert!(keeps("published: \"2026-03\"", r#"published >= "2026-03-01""#));
    assert!(!keeps("read: soon", r#"read > "2026-01-01""#) && !keeps("read: soon", r#"read < "2026-01-01""#));
}

#[test]
fn tags_extension_and_presence() {
    let mut n = note("Refs/a.MD", "empty:\nblank: \"\"\nlist: []\nzero: 0");
    n.tags = vec!["#Book/Fiction".into(), "read".into()];
    let is = |filter: &str| {
        assert!(unsupported(&expr(filter)).is_empty(), "{filter}");
        evaluate(&expr(filter), &n)
    };
    assert!(
        is(r##"file.hasTag("book")"##) && is(r##"file.hasTag("#read")"##) && is(r#"file.hasTag("x", "book/fiction")"#)
    );
    assert!(!is(r#"file.hasTag("boo")"#) && !is(r#"file.hasTag("book/fiction/x")"#));
    assert!(is(r#"file.ext == "md""#) && is(r#"file.ext != "pdf""#));
    assert!(is(r#"file.hasProperty("empty")"#) && !is(r#"file.hasProperty("none")"#));
    assert!(is("empty.isEmpty() && blank.isEmpty() && list.isEmpty() && note.none.isEmpty()") && is("!zero.isEmpty()"));
}

#[test]
fn unknown_expression_is_listed_not_guessed() {
    let n = note("a.md", "status: queued");
    for unknown in [
        "file.size > 10",
        "formula.age > 3",
        "file.mtime > now() - \"1 week\"",
        "year + 1 == 2020",
        "status == other",
        "status == null",
        "pub-year == 3",
        "title > \"M\"",
        "year > \"2019\"",
        "status",
        "authors.contains(this)",
        "status.lower() == \"queued\"",
        "!status == \"queued\"",
        "\"queued\" == status",
        "a == 1 == 2",
        "file.inFolder(\"../x\")",
        "read > date(\"soon\")",
    ] {
        assert_eq!(unsupported(&expr(unknown)), [unknown], "{unknown}");
        assert!(evaluate(&expr(unknown), &n), "{unknown} filters nothing");
        assert!(evaluate(&BaseFilter::Not(vec![expr(unknown)]), &n), "nor does its opposite: {unknown}");
        assert!(!evaluate(&expr(&format!("({unknown}) && status == \"x\"")), &n), "what is known still filters");
        assert!(evaluate(&expr(&format!("({unknown}) || status == \"x\"")), &n));
    }
    let twice = BaseFilter::And(vec![expr("now() && a == 1"), BaseFilter::Or(vec![expr("now()"), expr("today()")])]);
    assert_eq!(unsupported(&twice), ["now()", "today()"], "each is listed once");
}

#[test]
fn precedence() {
    assert!(keeps("a: 1", "a == 1 || a == 2 && a == 3"), "&& binds tighter");
    assert!(!keeps("a: 1", "(a == 1 || a == 2) && a == 3"));
    assert!(keeps("a: 1", "!(a == 2) && !(a == 3 || !(a == 1))"));
    assert!(keeps("a: 1", "!!(a == 1)") && !keeps("a: 1", "!a.isEmpty() && a == 2"));
}

#[test]
fn groups_combine_as_written() {
    let n = note("a.md", "a: 1");
    let (yes, no) = (|| expr("a == 1"), || expr("a == 2"));
    assert!(evaluate(&BaseFilter::Or(vec![no(), yes()]), &n) && !evaluate(&BaseFilter::And(vec![no(), yes()]), &n));
    assert!(evaluate(&BaseFilter::Not(vec![no(), no()]), &n) && !evaluate(&BaseFilter::Not(vec![no(), yes()]), &n));
    for empty in [BaseFilter::And(vec![]), BaseFilter::Or(vec![]), BaseFilter::Not(vec![]), expr("")] {
        assert!(evaluate(&empty, &n) && unsupported(&empty).is_empty(), "{empty:?}");
    }
}

#[test]
fn quoting() {
    assert!(keeps("a: \"x && y || (z\"", r#"a == "x && y || (z""#));
    assert!(keeps("a: it's", r#"a == "it's""#) && keeps("a: it's", r"a == 'it\'s'"));
    assert!(keeps(r#"a: say "hi""#, r#"a == "say \"hi\"""#) && keeps("a: 'c:\\d'", r#"a == "c:\\d""#));
    assert!(keeps("Prénom: Zoé", r#"Prénom == "Zoé""#));
}

#[test]
fn a_malformed_expression_never_panics() {
    let n = note("a.md", "a: 1");
    let (deep, bangs) = ("(".repeat(100_000), format!("{}a.isEmpty()", "!".repeat(100_000)));
    let nested = format!("{}a == 1{}", "(".repeat(5_000), ")".repeat(5_000));
    for bad in [
        "a ==",
        "== 1",
        "a == \"x",
        "a == 'é\\",
        "(a == 1",
        "a == 1)",
        "a == 1 &&",
        "&& a == 1",
        "a == 1 || || a == 2",
        "[(])",
        "a & b",
        "é💥",
        "note[",
        "note[\"a\"",
        "note.",
        ".",
        "file.hasTag()",
        "file.hasTag(\"a\",)",
        "- -1",
        "\\",
        &deep,
        &bangs,
        &nested,
    ] {
        assert!(evaluate(&expr(bad), &n), "{bad:.40}");
        assert_eq!(unsupported(&expr(bad)).len(), 1, "{bad:.40}");
    }
    let whole = "a == 2 && a == 1)";
    assert_eq!(unsupported(&expr(whole)), [whole], "brackets that do not match make the whole unreadable");
}

#[test]
fn sort_by_property() {
    use PropertyValue::*;
    let text = |s: &str| Text(s.into());
    let mut values = [
        None,
        Some(text("b")),
        Some(Number(10.)),
        Some(text("Éa")),
        Some(Number(9.)),
        Some(text(" ")),
        Some(text("f")),
    ];
    values.sort_by(|a, b| sort_order(a.as_ref(), b.as_ref(), false));
    let filled = [Number(9.), Number(10.), text("b"), text("Éa"), text("f")];
    assert_eq!(values[..5], filled.clone().map(Some));
    values.sort_by(|a, b| sort_order(a.as_ref(), b.as_ref(), true));
    let mut reversed = filled.map(Some);
    reversed.reverse();
    assert_eq!(values[..5], reversed, "empty values stay last");
    assert_eq!(sort_order(None, Some(&Null), true), Ordering::Equal);
    let link = List(vec!["[[Ada]]".into()]);
    assert_eq!(sort_order(Some(&link), Some(&text("Bob")), false), Ordering::Less, "a link sorts by its name");
}
