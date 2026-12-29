//! Reading a `.base` file: what is kept, and what is refused.

use logic::base::{BaseError, BaseFilter, BaseSort, parse_base};

use super::GUIDE_BASE;

fn expr(s: &str) -> BaseFilter {
    BaseFilter::Expr(s.into())
}

#[test]
fn a_base_is_read_whole() {
    let base = parse_base(GUIDE_BASE).unwrap();
    assert_eq!(
        base.filters,
        Some(BaseFilter::And(vec![expr("file.inFolder(\"References\")"), expr("file.hasProperty(\"citekey\")")]))
    );
    assert_eq!(base.formulas[0], ("name".into(), "file.asLink(title)".into()));
    assert_eq!(base.properties[0].0, "formula.name");
    assert_eq!(base.properties[0].1.display_name.as_deref(), Some("Title"));
    let [library, queue] = &base.views[..] else { panic!("two views") };
    assert_eq!((library.kind.as_str(), library.name.as_str()), ("table", "Library"));
    assert_eq!(library.group_by, Some(BaseSort { property: "status".into(), descending: false }));
    assert_eq!(library.order, ["formula.name", "authors", "year", "type", "formula.pdf_icon"]);
    assert_eq!(queue.filters, Some(expr("status == \"queued\"")));
    assert_eq!((queue.limit, queue.group_by.as_ref()), (None, None));
}

#[test]
fn a_view_keeps_its_sort_and_limit_and_ignores_the_rest() {
    let base = parse_base(
        "\u{feff}views:\r\n  - type: table\r\n    name: 2026\r\n    limit: 10\r\n    columnSize:\r\n      note.year: 90\r\n    \
         sort:\r\n      - property: note.year\r\n        direction: DESC\r\n      - property: title\r\n      - direction: ASC\r\n\
         summaries: {a: b}\r\n",
    )
    .unwrap();
    let view = &base.views[0];
    assert_eq!((view.name.as_str(), view.limit), ("2026", Some(10)));
    let sort = |property: &str, descending| BaseSort { property: property.into(), descending };
    assert_eq!(view.sort, [sort("note.year", true), sort("title", false)]);
}

#[test]
fn a_limit_that_is_no_count_is_no_limit() {
    for limit in ["-1", "ten", "1.5", "[1]"] {
        let base = parse_base(&format!("views:\n  - name: a\n    limit: {limit}\n")).unwrap();
        assert_eq!(base.views[0].limit, None, "{limit}");
    }
}

#[test]
fn filters_nest() {
    let base =
        parse_base("filters:\n  or:\n    - a == 1\n    - and:\n        - b == 2\n        - not: [c == 3]\n").unwrap();
    let not = BaseFilter::Not(vec![expr("c == 3")]);
    assert_eq!(base.filters, Some(BaseFilter::Or(vec![expr("a == 1"), BaseFilter::And(vec![expr("b == 2"), not])])));
}

#[test]
fn broken_yaml_is_an_error() {
    for yaml in ["filters: [", "a: \"x", "views:\n  - a: 1\n b: 2", "properties:\n  a: {}\n  a: {}"] {
        assert!(matches!(parse_base(yaml), Err(BaseError::Yaml(_))), "{yaml:?}");
    }
}

#[test]
fn hostile_nesting_never_panics() {
    let stairs: String = (0..3_000).map(|i| format!("{}and:\n{}-\n", " ".repeat(2 * i), " ".repeat(2 * i))).collect();
    for yaml in [
        format!("filters: {}", "[".repeat(100_000)),
        format!("filters: {}", "{and: [".repeat(100_000)),
        "- ".repeat(100_000),
        "? ".repeat(100_000),
        stairs,
    ] {
        assert!(matches!(parse_base(&yaml), Err(BaseError::Yaml(_))), "{yaml:.30}");
    }
}
