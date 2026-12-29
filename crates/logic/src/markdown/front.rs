//! Front matter (YAML header): where it ends, its keys and values, list pages, aliases.

use crate::front::{PropertyValue, block, get_property, properties, remove_property, set_property, typed};

/// Length of the front matter block, its closing line and that line's line ending
/// included; zero if there is none. It starts on line 1 with `---` and closes with `---`
/// or `...`; without a closing line, it is not a block.
pub fn front_matter(text: &str) -> usize {
    let mut at = 0;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        at += line.len();
        match (i, line.trim_end()) {
            (0, "---") => {}
            (0, _) => return 0,
            (_, "---" | "...") => return at,
            _ => {}
        }
    }
    0
}

/// Where to put the cursor when a note opens: at the start of its body, after the front matter,
/// the title line and the empty lines that follow it. The first key typed thus goes into
/// the text, without breaking the front matter nor renaming the note through its title.
pub fn body_start(text: &str) -> usize {
    let start = front_matter(text);
    let rest = &text[start..];
    let Some(title) = rest.find('\n') else {
        // A single line, with no ending: the cursor follows it, as it was left.
        return text.len();
    };
    let mut at = start + title + 1;
    for line in text[at..].split_inclusive('\n') {
        if !line.trim().is_empty() {
            break;
        }
        at += line.len();
    }
    at
}

/// Values of key `key` in the front matter, quotes removed: inline list (`[a, b]`),
/// comma-separated values, or a dash list on the following lines.
// ponytail: read by hand, for the two keys the app uses; no nested YAML nor indented
// key. A YAML library if other keys or richer values need reading.
pub fn front_values(text: &str, key: &str) -> Vec<String> {
    let clean = |value: &str| value.trim().trim_matches(['"', '\'']).trim().to_string();
    let mut lines = text[..front_matter(text)].lines().skip(1);
    let Some(rest) = lines.find_map(|line| Some(line.strip_prefix(key)?.strip_prefix(':')?.trim())) else {
        return Vec::new();
    };
    let values: Vec<String> = match rest.is_empty() {
        true => lines.map_while(|line| line.trim_start().strip_prefix("- ")).map(clean).collect(),
        false => rest
            .strip_prefix('[')
            .and_then(|list| list.strip_suffix(']'))
            .unwrap_or(rest)
            .split(',')
            .map(clean)
            .collect(),
    };
    values.into_iter().filter(|value| !value.is_empty()).collect()
}

/// Front matter keys, in the order they are written.
pub fn front_keys(text: &str) -> Vec<&str> {
    let lines = text[..front_matter(text)].lines().skip(1);
    let keys = lines.filter_map(|line| line.split_once(':')).map(|(key, _)| key);
    keys.filter(|key| !key.is_empty() && !key.starts_with([' ', '\t', '-', '#'])).collect()
}

/// Table of notes: one column per key of their front matter, in order of appearance,
/// and for each note its values (several values: separated by commas).
pub fn list_table(notes: &[&str]) -> (Vec<String>, Vec<Vec<String>>) {
    let mut keys: Vec<String> = Vec::new();
    for key in notes.iter().flat_map(|text| front_keys(text)) {
        if !keys.iter().any(|known| known == key) {
            keys.push(key.to_string());
        }
    }
    let rows = notes.iter().map(|text| keys.iter().map(|key| front_values(text, key).join(", ")).collect()).collect();
    (keys, rows)
}

/// The note once a cell of a list page is typed: key `key` of its front matter becomes `value`, and nothing
/// else changes in the file. An empty value removes the key, and the front matter with its last key. A list
/// stays a list, its values separated by commas. The key is given as `front_keys` found it, quotes included.
/// `front::set_property` does the writing; a front matter it cannot edit safely is left as it is.
pub fn set_front(text: &str, key: &str, value: &str) -> String {
    let named = properties(&format!("---\n{key}:\n---\n")).into_iter().next();
    let key = named.map_or_else(|| key.to_string(), |(name, _)| name);
    let value = value.trim();
    if value.is_empty() {
        return remove_property(text, &key);
    }
    let new = match (get_property(text, &key), typed(value)) {
        (Some(PropertyValue::List(old)), _) => {
            // A cell confirmed as it was: a value that holds a comma is not cut in two.
            if old.join(", ") == value {
                return text.to_string();
            }
            PropertyValue::List(value.split(',').map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect())
        }
        // `"2020"` in quotes was meant as a text: so is the year typed over it.
        (Some(PropertyValue::Text(old)), _) if !matches!(typed(&old), PropertyValue::Text(_)) => value.into(),
        (_, typed) => typed,
    };
    set_property(text, &key, &new)
}

/// A table row passes the filter: the text is searched in all its cells, or,
/// written `key:text`, in that key's column; ignoring case.
pub fn row_kept(keys: &[String], cells: &[String], filter: &str) -> bool {
    let filter = filter.trim().to_lowercase();
    let column = filter.split_once(':').and_then(|(key, word)| {
        Some((keys.iter().rposition(|k| k.to_lowercase() == key.trim())?, word.trim().to_string()))
    });
    match column {
        Some((at, word)) => cells.get(at).is_some_and(|cell| cell.to_lowercase().contains(&word)),
        None => cells.iter().any(|cell| cell.to_lowercase().contains(&filter)),
    }
}

/// Order of two table cells: numbers by their value, the rest ignoring case;
/// an empty cell comes after the others.
pub fn cell_order(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.trim().replace(',', ".").parse::<f64>(), b.trim().replace(',', ".").parse::<f64>()) {
        (Ok(x), Ok(y)) => x.total_cmp(&y),
        _ => a.is_empty().cmp(&b.is_empty()).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())),
    }
}

/// Other names of the note, given by `aliases` or `alias` in its front matter: a `[[link]]` can
/// target it by one of them.
pub fn aliases(text: &str) -> Vec<String> {
    front_list(text, ["aliases", "alias"], &[','])
}

/// The tags of the front matter, `tags` or `tag`, without their `#`, as written.
pub fn front_tags(text: &str) -> Vec<String> {
    let tags = front_list(text, ["tags", "tag"], &[',', ' ']);
    tags.iter().map(|tag| tag.trim_start_matches('#').to_string()).filter(|tag| !tag.is_empty()).collect()
}

/// The items of a property known under two names, in any case and any form YAML has. A plain text is cut at
/// `cuts`. When the block is not valid YAML, the line of the key is still read on its own.
fn front_list(text: &str, keys: [&str; 2], cuts: &[char]) -> Vec<String> {
    let Some(yaml) = block(text).map(|at| &text[at]) else { return Vec::new() };
    // The second name is the start of the first: most notes have neither, and YAML is slow to read.
    if !yaml.to_ascii_lowercase().contains(&keys[1][..3]) {
        return Vec::new();
    }
    let properties = properties(text);
    let found = properties.iter().filter(|(key, _)| keys.iter().any(|k| key.eq_ignore_ascii_case(k)));
    let mut items: Vec<String> = found
        .flat_map(|(_, value)| match value {
            PropertyValue::List(items) => items.clone(),
            other => other.text().split(cuts).map(|item| item.trim().trim_matches(['"', '\'']).to_string()).collect(),
        })
        .collect();
    if properties.is_empty() {
        let text = text.trim_start_matches('\u{feff}');
        items = keys.iter().flat_map(|key| front_values(text, key)).collect();
    }
    items.into_iter().map(|item| item.trim().to_string()).filter(|item| !item.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_written_safely() {
        // What the plain text edit did wrong: a second block before the mark, invalid YAML, lines left behind,
        // a lost comment, one LF line in a CRLF note.
        assert_eq!(set_front("\u{feff}---\na: 1\n---\n", "a", "2"), "\u{feff}---\na: 2\n---\n");
        assert_eq!(set_front("---\na: x # c\n---\n", "a", "Title: sub"), "---\na: \"Title: sub\" # c\n---\n");
        assert_eq!(set_front("---\na: |\n  one\n  two\n---\n", "a", "x"), "---\na: x\n---\n");
        assert_eq!(set_front("---\r\na: 1\r\n---\r\n", "b", "2"), "---\r\na: 1\r\nb: 2\r\n---\r\n");
        // The key as `front_keys` gives it.
        assert_eq!(set_front("---\n\"a b\": 1\n---\n", "\"a b\"", "2"), "---\n\"a b\": 2\n---\n");
        // A text stays a text, and a comma inside a value is no reason to cut it when nothing was typed.
        assert_eq!(set_front("---\na: \"2020\"\n---\n", "a", "2021"), "---\na: \"2021\"\n---\n");
        let list = "---\na: [x, \"y, z\"]\n---\n";
        assert_eq!(set_front(list, "a", "x, y, z"), list);
        // Not safe to edit: left as it is.
        assert_eq!(set_front("---\na: 1\na: 2\n---\n", "a", "3"), "---\na: 1\na: 2\n---\n");
    }

    #[test]
    fn tags_and_aliases_come_in_every_form_of_yaml() {
        for front in [
            "tags: [a, B/c]",
            "tags: a, B/c",
            "tags: a B/c",
            "Tags:\n  - a\n  - '#B/c'",
            "tag:\n- a\n- B/c",
            "tags:\n\n  - a\n  - B/c",
            "tags: [a, B/c] # why",
            "tag: [a,\n B/c]",
            "\"tags\": [a, B/c]",
            // Not YAML, for a key is written twice: the line is still read.
            "tags: [a, B/c]\nx: 1\nx: 2",
        ] {
            assert_eq!(front_tags(&format!("---\n{front}\n---\n")), ["a", "B/c"], "{front}");
            let marked = format!("\u{feff}---\r\n{}\r\n---\r\n", front.replace('\n', "\r\n"));
            assert_eq!(front_tags(&marked), ["a", "B/c"], "{front}");
        }
        assert_eq!(aliases("---\nalias: One name\n---\n"), ["One name"]);
        assert_eq!(aliases("---\naliases:\n  - One name\n  - \"Two, three\"\n---\n"), ["One name", "Two, three"]);
        assert!(aliases("---\ntags: a\n---\nalias: b").is_empty() && front_tags("tags: a").is_empty());
    }

    #[test]
    fn what_is_typed_has_a_type() {
        use PropertyValue::*;
        assert_eq!((typed("9"), typed("-1.5"), typed("true")), (Number(9.), Number(-1.5), Bool(true)));
        for text in ["1.10", "007", "1e3", "null", "", "2026-01-31", "[a]", "x"] {
            assert_eq!(typed(text), text.into());
        }
    }
}
