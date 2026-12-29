//! Which notes are worth searching for links to one note. A merge looks at every note of the vault, and most name
//! it nowhere: to know that is some twenty times quicker than to read their links.

use unicode_normalization::UnicodeNormalization;

/// The names a link can reach a note by.
pub(super) struct Names(Vec<String>);

impl Names {
    pub fn new(names: &[String]) -> Names {
        Names(names.iter().map(|name| fold(name)).collect())
    }

    /// The text may have a link with one of the names. It says yes in doubt: `%20` and `\_` hide a name.
    pub fn may_be_in(&self, text: &str) -> bool {
        text.contains(['%', '\\']) || {
            let text = fold(text);
            self.0.iter().any(|name| text.contains(name))
        }
    }
}

/// Without case or accent encoding, whatever stands around: a sigma is written in another way at the end of a word,
/// and a name ends elsewhere in `[[name.md]]`.
fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.chars().flat_map(char::to_lowercase).map(|c| if c == 'ς' { 'σ' } else { c }).nfc().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_seen_however_it_is_written() {
        let names = Names::new(&["Café ΟΔΟΣ".into(), "Smith's note".into()]);
        for text in
            ["[[cafe\u{301} οδοσ.md]]", "[[x/CAFÉ οδος#a|b]]", "[a](smith's NOTE.md)", "[a](Caf%C3%A9)", "a\\_b"]
        {
            assert!(names.may_be_in(text), "{text}");
        }
        for text in ["", "[[Cafe]]", "Smith wrote a note", "[[οδος]]"] {
            assert!(!names.may_be_in(text), "{text}");
        }
    }
}
