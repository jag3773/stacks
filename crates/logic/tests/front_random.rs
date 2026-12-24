//! Notes made of random pieces of YAML: an edit never panics, and never does something else than asked.

use logic::front::{PropertyValue, front_matter_problem, properties, remove_property, rename_property, set_property};

const PIECES: &[&str] = &[
    "k", "a", "é", "k:", "a: ", "b: ", "k: ", " ", "  ", "\n", "\n", "\n", "\r\n", "\n  ", "\n- ", "\n  - ", "- ", "[",
    "]", ", ", "{", "}", "\"", "'", "\\", " # c", "#", "|", "|+\n  ", ">-\n  ", "&x ", "*x", "!!str ", "!t ", "? ",
    "1", "null", "~", "\t", "\r", "🦀", "\u{feff}", "\u{85}", "\u{2028}", "\n---\n", "\n...\n", "%", ":",
];

/// A small generator with a fixed seed: the same notes at every run.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[test]
fn random_notes_are_edited_or_left_alone() {
    let mut random = Random(0x5eed);
    let list = PropertyValue::List(vec!["x".into(), "[[y]]".into()]);
    let values = ["t".into(), "one\ntwo".into(), list, PropertyValue::List(Vec::new()), PropertyValue::Null];
    let (mut edited, mut refused) = (0, 0);
    for _ in 0..12_000 {
        let pieces: String = (0..1 + random.below(14)).map(|_| PIECES[random.below(PIECES.len())]).collect();
        let note = format!("---\n{pieces}\n---\nbody\n");
        let before = properties(&note);
        let problem = front_matter_problem(&note);
        for value in &values {
            let new = set_property(&note, "k", value);
            let mut wanted = before.clone();
            match wanted.iter_mut().find(|(key, _)| key == "k") {
                Some((_, old)) => *old = value.clone(),
                None => wanted.push(("k".into(), value.clone())),
            }
            if problem.is_some() {
                assert_eq!(new, note);
            } else if new == note && before != wanted {
                refused += 1;
            } else {
                edited += 1;
                assert_eq!(properties(&new), wanted, "{note:?} gave {new:?}");
            }
        }
        for (key, _) in &before {
            let mut wanted = before.clone();
            wanted.retain(|(name, _)| name != key);
            let removed = remove_property(&note, key);
            assert!(removed == note || properties(&removed) == wanted, "{note:?} gave {removed:?}");
            let renamed = rename_property(&note, key, "n: 1");
            assert!(renamed == note || properties(&renamed).iter().any(|(name, _)| name == "n: 1"));
        }
    }
    // A mark in the middle of a block is the one known case that is refused without a reason.
    assert!(edited > 9_000 && refused < 20, "{edited} edited, {refused} refused");
}
