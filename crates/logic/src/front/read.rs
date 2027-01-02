use std::ops::Range;

use saphyr::{Scalar, ScalarStyle, Yaml, YamlLoader};
use saphyr_parser::{BufferedInput, Event, Parser, ScanError, SpannedEventReceiver};

use super::PropertyValue;
use crate::{lang::tr, markdown::front_matter};

pub fn block(note: &str) -> Option<Range<usize>> {
    let mark = if note.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    let text = &note[mark..];
    let whole = &text[..front_matter(text)];
    let start = whole.find('\n')? + 1;
    let close = whole.trim_end_matches(['\r', '\n']).rfind('\n')? + 1;
    (start <= close).then_some(mark + start..mark + close)
}

const DEEPEST: usize = 100;

pub(super) fn unreadable(e: &ScanError) -> String {
    let line = e.marker().line() + 1;
    let (near, what) = (
        tr("look near line", "regardez vers la ligne"),
        tr("a quote or a bracket may not be closed there", "un guillemet ou un crochet n'y est peut-être pas fermé"),
    );
    format!("{near} {line}, {what}")
}

fn load(yaml: &str) -> Result<Option<Yaml<'_>>, String> {
    let mut loader = YamlLoader::<Yaml>::default();
    loader.early_parse(false);
    let mut depth = 0;
    let mut parser = Parser::new(BufferedInput::new(yaml.chars()));
    while let Some(event) = parser.next_event() {
        let (event, span) = event.map_err(|e| unreadable(&e))?;
        match event {
            Event::SequenceStart(..) | Event::MappingStart(..) => depth += 1,
            Event::SequenceEnd | Event::MappingEnd => depth -= 1,
            _ => {}
        }
        if depth > DEEPEST {
            return Err(tr("the lists are nested too deep", "les listes sont trop imbriquées").to_string());
        }
        loader.on_event(event, span);
    }
    if let Some(e) = loader.error() {
        return Err(e.to_string());
    }
    Ok(loader.into_documents().into_iter().next())
}

pub fn read_problem(note: &str) -> Option<String> {
    match load(&note[block(note)?]) {
        Err(why) => Some(why),
        Ok(None | Some(Yaml::Mapping(_))) => None,
        Ok(Some(Yaml::Representation(text, ScalarStyle::Plain, _))) if matches!(&*text, "" | "~" | "null") => None,
        Ok(Some(_)) => Some("the block holds no key".to_string()),
    }
}

pub fn properties(note: &str) -> Vec<(String, PropertyValue)> {
    let Some(at) = block(note) else { return Vec::new() };
    match load(&note[at]) {
        Ok(Some(Yaml::Mapping(map))) => map.iter().map(|(k, v)| (inline(k), value(v))).collect(),
        _ => Vec::new(),
    }
}

pub fn get_property(note: &str, key: &str) -> Option<PropertyValue> {
    properties(note).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub(super) fn nested(note: &str) -> Vec<String> {
    let Some(Ok(Some(Yaml::Mapping(map)))) = block(note).map(|at| load(&note[at])) else { return Vec::new() };
    let plain = |node: &Yaml| is_link(node).is_some() || !matches!(node, Yaml::Sequence(_) | Yaml::Mapping(_));
    let nested = |node: &Yaml| match node {
        Yaml::Sequence(items) if is_link(node).is_none() => !items.iter().all(plain),
        _ => !plain(node),
    };
    map.iter().filter(|(_, node)| nested(node)).map(|(key, _)| inline(key)).collect()
}

pub fn typed(text: &str) -> PropertyValue {
    match scalar(&Yaml::Representation(text.into(), ScalarStyle::Plain, None)) {
        Some(value @ (PropertyValue::Number(_) | PropertyValue::Bool(_))) if value.text() == text => value,
        _ => PropertyValue::Text(text.to_string()),
    }
}

pub(super) fn raw_items(yaml: &str, key: &str) -> Option<Vec<String>> {
    let Ok(Some(Yaml::Mapping(map))) = load(yaml) else { return None };
    let (_, node) = map.iter().find(|(k, _)| inline(k) == key)?;
    match node {
        Yaml::Sequence(items) if is_link(node).is_none() => Some(items.iter().map(inline).collect()),
        _ => None,
    }
}

pub(super) fn is_nested(yaml: &str, key: &str) -> bool {
    fn has_keys(node: &Yaml) -> bool {
        match node {
            Yaml::Mapping(_) => true,
            Yaml::Sequence(items) => items.iter().any(has_keys),
            Yaml::Tagged(_, inner) => has_keys(inner),
            _ => false,
        }
    }
    let Ok(Some(Yaml::Mapping(map))) = load(yaml) else { return false };
    map.iter().any(|(k, v)| inline(k) == key && has_keys(v))
}

fn value(node: &Yaml) -> PropertyValue {
    match node {
        Yaml::Sequence(items) if is_link(node).is_none() => {
            PropertyValue::List(items.iter().map(inline).filter(|s| !s.is_empty()).collect())
        }
        _ => scalar(node).unwrap_or_else(|| PropertyValue::Text(inline(node))),
    }
}

fn scalar(node: &Yaml) -> Option<PropertyValue> {
    let resolved = match node {
        Yaml::Representation(text, style, tag) => {
            let digits = text.trim_start_matches(['-', '+']);
            let code = digits.len() > 1 && digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit());
            if *style == ScalarStyle::Plain && (code || digits.len() > 15 && digits.bytes().all(|b| b.is_ascii_digit()))
            {
                return Some(PropertyValue::Text(text.to_string()));
            }
            Scalar::parse_from_cow_and_metadata(text.clone(), *style, tag.as_ref())?
        }
        Yaml::Value(scalar) => scalar.clone(),
        Yaml::Tagged(_, inner) => return scalar(inner),
        _ => return None,
    };
    Some(match resolved {
        Scalar::Null => PropertyValue::Null,
        Scalar::Boolean(b) => PropertyValue::Bool(b),
        Scalar::Integer(n) => PropertyValue::Number(n as f64),
        Scalar::FloatingPoint(n) => PropertyValue::Number(n.into_inner()),
        Scalar::String(s) => PropertyValue::Text(s.into_owned()),
    })
}

fn is_link(node: &Yaml) -> Option<String> {
    let Yaml::Sequence(outer) = node else { return None };
    let [Yaml::Sequence(inner)] = &outer[..] else { return None };
    match &inner[..] {
        [name @ (Yaml::Representation(..) | Yaml::Value(_))] => Some(format!("[[{}]]", inline(name))),
        _ => None,
    }
}

fn inline(node: &Yaml) -> String {
    match node {
        Yaml::Sequence(items) => {
            is_link(node).unwrap_or_else(|| items.iter().map(inline).collect::<Vec<_>>().join(", "))
        }
        Yaml::Mapping(map) => {
            map.iter().map(|(k, v)| format!("{}: {}", inline(k), inline(v))).collect::<Vec<_>>().join(", ")
        }
        Yaml::Representation(text, ScalarStyle::Plain, None) => match scalar(node) {
            Some(PropertyValue::Null) => String::new(),
            _ => text.to_string(),
        },
        _ => scalar(node).map(|v| v.text()).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(yaml: &str, key: &str) -> Option<PropertyValue> {
        get_property(&format!("---\n{yaml}\n---\nbody\n"), key)
    }

    #[test]
    fn values_have_their_type() {
        use PropertyValue::*;
        let text = |s: &str| Some(Text(s.into()));
        let list = |items: &[&str]| Some(List(items.iter().map(|s| s.to_string()).collect()));
        assert_eq!(get("year: 2020", "year"), Some(Number(2020.)));
        assert_eq!(get("isbn: 9780306406157", "isbn").unwrap().text(), "9780306406157");
        assert_eq!(get("isbn: 0306406152", "isbn"), text("0306406152"));
        assert_eq!(get("id: 12345678901234567890", "id"), text("12345678901234567890"));
        assert_eq!(get("a: \"2020\"", "a"), text("2020"));
        assert_eq!(get("done: true", "done"), Some(Bool(true)));
        assert_eq!(get("a:", "a"), Some(Null));
        assert_eq!(get("a: x # why", "a"), text("x"));
        assert_eq!(get("date: 2026-01-31", "date"), text("2026-01-31"));
        assert_eq!(get("a: [x, \"y, z\"]", "a"), list(&["x", "y, z"]));
        assert_eq!(get("a:\n  - x\n  - 1.10\n  -", "a"), list(&["x", "1.10"]));
        assert_eq!(get("a: |\n  one\n  two", "a"), text("one\ntwo\n"));
        assert_eq!(get("a: [x,\n  y]", "a"), list(&["x", "y"]));
        assert_eq!(get("b: 1", "a"), None);
    }

    #[test]
    fn a_link_without_quotes_is_a_link() {
        assert_eq!(get("a: [[Ada Lovelace]]", "a"), Some("[[Ada Lovelace]]".into()));
        assert_eq!(
            get("a:\n  - [[Ada]]\n  - \"[[Bob]]\"", "a"),
            Some(PropertyValue::List(vec!["[[Ada]]".into(), "[[Bob]]".into()]))
        );
    }

    #[test]
    fn the_block_is_found_whatever_surrounds_it() {
        for note in ["---\na: 1\n---\n", "\u{feff}---\r\na: 1\r\n---\r\nx", "---\na: 1\n..."] {
            assert_eq!(note[block(note).unwrap()].trim(), "a: 1", "{note:?}");
            assert_eq!(get_property(note, "a"), Some(PropertyValue::Number(1.)));
        }
        assert_eq!(block("---\n---\nx"), Some(4..4));
        assert!(block("a: 1\n---\n").is_none() && block("---\na: 1\n").is_none() && block("").is_none());
    }

    #[test]
    fn a_block_that_cannot_be_read_says_why() {
        let problem = |yaml: &str| read_problem(&format!("---\n{yaml}\n---\n"));
        assert!(problem("a: 1\na: 2").unwrap().contains("duplicated"));
        assert!(problem("a: \"x").is_some() && problem("just text").is_some());
        assert_eq!(problem("a: 1\n# note"), None);
        assert_eq!(problem(""), None);
        assert_eq!(problem("# only a comment"), None);
        assert_eq!(read_problem("no block"), None);
        assert!(properties("---\na: 1\na: 2\n---\n").is_empty());
        for (open, close) in [("- ", ""), ("[", "]"), ("{a: ", "}")] {
            let deep = |n: usize| problem(&format!("a:\n  {}{}", open.repeat(n), close.repeat(n)));
            assert!(deep(50).is_none() && deep(5_000).is_some() && deep(50_000).is_some(), "{open}");
        }
    }
}
