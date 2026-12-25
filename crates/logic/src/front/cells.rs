//! A property as a cell shows it and as someone types it: one line of text, a list with commas between its items.

use super::{
    PropertyValue,
    read::{nested, properties},
    typed,
};

/// The items on one line, in the way `split_items` reads back: an item that a comma would cut is in quotes.
pub fn join_items(items: &[String]) -> String {
    let written = items.iter().map(|item| {
        // A link left open would run to the end of the next one.
        let open = item.rfind("[[").is_some_and(|at| !item[at..].contains("]]"));
        if !open && split_items(item) == [item.as_str()] {
            return item.clone();
        }
        format!("\"{}\"", item.replace('\\', "\\\\").replace('"', "\\\""))
    });
    written.collect::<Vec<_>>().join(", ")
}

/// The items of a list typed on one line. A comma inside `[[a link]]` or inside quotes does not cut.
pub fn split_items(line: &str) -> Vec<String> {
    let (mut items, mut item, mut rest) = (Vec::new(), String::new(), line);
    while let Some(c) = rest.chars().next() {
        if c == '"'
            && item.trim().is_empty()
            && let Some((quoted, after)) = unquote(&rest[1..])
        {
            items.push(quoted);
            item.clear();
            rest = after;
            continue;
        }
        let link = rest.starts_with("[[").then(|| rest.find("]]")).flatten().map(|end| end + 2);
        let taken = link.unwrap_or(c.len_utf8());
        if c == ',' {
            items.push(std::mem::take(&mut item).trim().to_string());
        } else {
            item.push_str(&rest[..taken]);
        }
        rest = &rest[taken..];
    }
    items.push(item.trim().to_string());
    items.retain(|item| !item.is_empty());
    items
}

/// The text up to the closing quote, and what follows the comma after it. `None` when nothing closes it there.
fn unquote(text: &str) -> Option<(String, &str)> {
    let (mut out, mut chars) = (String::new(), text.char_indices());
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?.1),
            '"' => {
                let after = text[i + 1..].trim_start();
                let next = if after.is_empty() { Some(after) } else { after.strip_prefix(',') };
                return next.map(|next| (out, next));
            }
            _ => out.push(c),
        }
    }
    None
}

/// The property `key` once `text` is typed in place of `old`. A list stays a list, a text that looked like a number
/// (`"1998"`) stays a text, and nothing typed is nothing. A new `tags` or `aliases` is a list, as every note has them.
pub fn retyped(key: &str, old: Option<&PropertyValue>, text: &str) -> PropertyValue {
    let text = text.trim();
    let list = match old {
        None | Some(PropertyValue::Null) => matches!(key, "tags" | "aliases" | "cssclasses"),
        Some(old) => matches!(old, PropertyValue::List(_)),
    };
    match old {
        _ if list => PropertyValue::List(split_items(text)),
        _ if text.is_empty() => PropertyValue::Null,
        Some(PropertyValue::Text(old)) if !matches!(typed(old), PropertyValue::Text(_)) => {
            PropertyValue::Text(text.to_string())
        }
        _ => typed(text),
    }
}

/// A property as a cell takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: String,
    pub value: PropertyValue,
    /// One line holds the value and gives it back: it is not several lines of text, nor keys inside a key.
    pub one_line: bool,
}

/// The properties of the note as cells, in order. A block that is not valid YAML has none.
pub fn cells(note: &str) -> Vec<Property> {
    let nested = nested(note);
    let cell = |(name, value): (String, PropertyValue)| {
        let lines = match &value {
            PropertyValue::Text(text) => text.contains('\n'),
            PropertyValue::List(items) => items.iter().any(|item| item.contains('\n')),
            _ => false,
        };
        Property { one_line: !lines && !nested.contains(&name), name, value }
    };
    properties(note).into_iter().map(cell).collect()
}

/// `2026-12-25`, with or without an hour after it.
pub fn is_date(text: &str) -> bool {
    let (day, hour) = text.split_at_checked(10).unwrap_or((text, ""));
    let mut parts = day.split('-').map(|part| part.parse::<u32>().ok().filter(|_| !part.starts_with('+')));
    let (Some(Some(_)), Some(Some(month)), Some(Some(d)), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    day.len() == 10
        && day.as_bytes()[4] == b'-'
        && day.as_bytes()[7] == b'-'
        && (1..=12).contains(&month)
        && (1..=31).contains(&d)
        && (hour.is_empty() || hour.starts_with(['T', ' ']) && hour[1..].starts_with(|c: char| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn a_list_on_one_line_reads_back_the_same() {
        for items in [
            list(&["mind", "cognition"]),
            list(&["[[Clark, Andy]]", "[[Chalmers|David, the other]]", "x [[a, b]] y"]),
            list(&["Clark, Andy", "say \"hi\"", "\"quoted\"", "back\\slash, comma", "été 🙂"]),
            list(&["[[open", "a]], b"]),
            list(&["\"", "\",\"", "\\"]),
            list(&[]),
        ] {
            assert_eq!(split_items(&join_items(&items)), items, "{}", join_items(&items));
        }
        assert_eq!(join_items(&list(&["[[Clark, Andy]]", "b"])), "[[Clark, Andy]], b", "a link needs no quotes");
        assert_eq!(split_items(" a ,, b , "), list(&["a", "b"]));
        assert_eq!(split_items("\"a, b\" c"), list(&["\"a", "b\" c"]), "a quote in the middle is only a character");
    }

    #[test]
    fn what_is_typed_keeps_the_kind_of_the_value() {
        let text = |t: &str| PropertyValue::Text(t.into());
        assert_eq!(retyped("year", Some(&PropertyValue::Number(1998.)), "1999"), PropertyValue::Number(1999.));
        assert_eq!(retyped("year", Some(&text("1998")), " 1999 "), text("1999"), "it was in quotes");
        assert_eq!(retyped("status", Some(&text("reading")), "read"), text("read"));
        assert_eq!(retyped("status", Some(&text("reading")), "  "), PropertyValue::Null);
        assert_eq!(retyped("k", Some(&PropertyValue::List(list(&["a"]))), "b"), PropertyValue::List(list(&["b"])));
        assert_eq!(retyped("k", Some(&PropertyValue::List(list(&["a"]))), ""), PropertyValue::List(vec![]));
        assert_eq!(retyped("tags", None, "a, b"), PropertyValue::List(list(&["a", "b"])));
        assert_eq!(retyped("read", None, "true"), PropertyValue::Bool(true));
        assert_eq!(retyped("doi", None, "10.1093/analys/58.1.7"), text("10.1093/analys/58.1.7"));
    }

    #[test]
    fn a_line_does_not_hold_everything() {
        let note = "---\na: x\nb:\n  c: 1\nd: [[A]]\ne: |\n  un\n  deux\nf: [x, {y: 1}]\ng: [[1, 2], 3]\nh: \"[1, 2]\"\ni: [x, \"[[B]]\"]\nj: {}\n---\n";
        let lines: String = cells(note).iter().filter(|cell| cell.one_line).map(|cell| cell.name.as_str()).collect();
        assert_eq!(lines, "adhi");
        assert_eq!(cells("---\na: [\n---\n"), []);
    }

    #[test]
    fn a_day_is_told_from_other_text() {
        for (day, is) in [
            ("2026-12-25", true),
            ("2026-12-25T10:00", true),
            ("2026-12-25 10:00", true),
            ("2026-13-25", false),
            ("2026-1-25", false),
            ("26-12-2025", false),
            ("2026-12-25x", false),
            ("été-12-25", false),
            ("", false),
        ] {
            assert_eq!(is_date(day), is, "{day}");
        }
    }
}
