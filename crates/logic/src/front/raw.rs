//! Moving a property from one note to another as it is written, for a value `PropertyValue` cannot hold.

use super::{
    edit::{after_mark, find, first_that_holds, line_ending},
    get_property, properties,
    read::{block, is_nested},
};

/// The lines of a property that holds other properties. `None` for one whose value reads as it is, and when
/// the block cannot be edited.
pub fn nested_lines<'a>(note: &'a str, key: &str) -> Option<&'a str> {
    let (at, entry) = find(note, key)?;
    is_nested(&note[at.clone()], key).then(|| &note[at.start + entry.lines.start..at.start + entry.lines.end])
}

/// The note with these lines, those of the property `key` of another note, at the end of its block. `None`
/// when they would not read back the same there, or when the note has the property.
pub fn add_lines(note: &str, key: &str, lines: &str) -> Option<String> {
    let value = get_property(&format!("---\n{}\n---\n", lines.trim_end_matches(['\r', '\n'])), key)?;
    let mut wanted = properties(note);
    if wanted.iter().any(|(name, _)| name == key) {
        return None;
    }
    wanted.push((key.to_string(), value));
    let end = line_ending(note);
    let lines: String = lines.lines().map(|line| format!("{line}{end}")).collect();
    let new = match block(note) {
        Some(at) => format!("{}{lines}{}", &note[..at.end], &note[at.end..]),
        None => {
            let body = after_mark(note);
            format!("{}---{end}{lines}---{end}{body}", &note[..note.len() - body.len()])
        }
    };
    Some(first_that_holds(note, [new], &wanted)).filter(|new| new != note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_that_holds_others_moves_as_it_is_written() {
        let from = "---\na: 1\nsync:\n  id: x # why\n  list:\n    - 1.10\nb: [y]\nc: {d: 1}\nl:\n  - k: v\n---\n";
        let lines = nested_lines(from, "sync").unwrap();
        assert_eq!(lines, "sync:\n  id: x # why\n  list:\n    - 1.10\n");
        assert_eq!(nested_lines(from, "c"), Some("c: {d: 1}\n"));
        assert_eq!(nested_lines(from, "l"), Some("l:\n  - k: v\n"));
        assert!(["a", "b", "none"].iter().all(|key| nested_lines(from, key).is_none()));
        assert_eq!(add_lines("---\nt: 1\n---\nbody", "sync", lines), Some(format!("---\nt: 1\n{lines}---\nbody")));
        assert_eq!(add_lines("body\n", "sync", lines), Some(format!("---\n{lines}---\nbody\n")));
        assert_eq!(add_lines("\u{feff}x", "c", "c: {d: 1}\n"), Some("\u{feff}---\nc: {d: 1}\n---\nx".to_string()));
        let crlf = add_lines("---\r\nt: 1\r\n---\r\n", "c", "c: {d: 1}\n").unwrap();
        assert_eq!(crlf, "---\r\nt: 1\r\nc: {d: 1}\r\n---\r\n");
        assert_eq!(add_lines("---\nsync: 2\n---\n", "sync", lines), None);
        assert_eq!(add_lines("---\n  t: 1\n---\n", "sync", lines), None);
        assert_eq!(add_lines("---\nt: \"x\n---\n", "sync", lines), None);
    }
}
