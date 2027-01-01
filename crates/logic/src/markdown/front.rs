use crate::front::{PropertyValue, block, get_property, properties, remove_property, set_property, typed};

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

pub fn body_start(text: &str) -> usize {
    let start = front_matter(text);
    let rest = &text[start..];
    let Some(title) = rest.find('\n') else {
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

pub fn front_keys(text: &str) -> Vec<&str> {
    let lines = text[..front_matter(text)].lines().skip(1);
    let keys = lines.filter_map(|line| line.split_once(':')).map(|(key, _)| key);
    keys.filter(|key| !key.is_empty() && !key.starts_with([' ', '\t', '-', '#'])).collect()
}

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

pub fn set_front(text: &str, key: &str, value: &str) -> String {
    let named = properties(&format!("---\n{key}:\n---\n")).into_iter().next();
    let key = named.map_or_else(|| key.to_string(), |(name, _)| name);
    let value = value.trim();
    if value.is_empty() {
        return remove_property(text, &key);
    }
    let new = match (get_property(text, &key), typed(value)) {
        (Some(PropertyValue::List(old)), _) => {
            if old.join(", ") == value {
                return text.to_string();
            }
            PropertyValue::List(value.split(',').map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect())
        }
        (Some(PropertyValue::Text(old)), _) if !matches!(typed(&old), PropertyValue::Text(_)) => value.into(),
        (_, typed) => typed,
    };
    set_property(text, &key, &new)
}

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

pub fn cell_order(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.trim().replace(',', ".").parse::<f64>(), b.trim().replace(',', ".").parse::<f64>()) {
        (Ok(x), Ok(y)) => x.total_cmp(&y),
        _ => a.is_empty().cmp(&b.is_empty()).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())),
    }
}

pub fn aliases(text: &str) -> Vec<String> {
    front_list(text, ["aliases", "alias"], &[','])
}

pub fn front_tags(text: &str) -> Vec<String> {
    let tags = front_list(text, ["tags", "tag"], &[',', ' ']);
    tags.iter().map(|tag| tag.trim_start_matches('#').to_string()).filter(|tag| !tag.is_empty()).collect()
}

fn front_list(text: &str, keys: [&str; 2], cuts: &[char]) -> Vec<String> {
    let Some(yaml) = block(text).map(|at| &text[at]) else { return Vec::new() };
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
        assert_eq!(set_front("\u{feff}---\na: 1\n---\n", "a", "2"), "\u{feff}---\na: 2\n---\n");
        assert_eq!(set_front("---\na: x # c\n---\n", "a", "Title: sub"), "---\na: \"Title: sub\" # c\n---\n");
        assert_eq!(set_front("---\na: |\n  one\n  two\n---\n", "a", "x"), "---\na: x\n---\n");
        assert_eq!(set_front("---\r\na: 1\r\n---\r\n", "b", "2"), "---\r\na: 1\r\nb: 2\r\n---\r\n");
        assert_eq!(set_front("---\n\"a b\": 1\n---\n", "\"a b\"", "2"), "---\n\"a b\": 2\n---\n");
        assert_eq!(set_front("---\na: \"2020\"\n---\n", "a", "2021"), "---\na: \"2021\"\n---\n");
        let list = "---\na: [x, \"y, z\"]\n---\n";
        assert_eq!(set_front(list, "a", "x, y, z"), list);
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
