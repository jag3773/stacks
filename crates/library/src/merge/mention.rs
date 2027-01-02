use unicode_normalization::UnicodeNormalization;

pub(super) struct Names(Vec<String>);

impl Names {
    pub fn new(names: &[String]) -> Names {
        Names(names.iter().map(|name| fold(name)).collect())
    }

    pub fn may_be_in(&self, text: &str) -> bool {
        text.contains(['%', '\\']) || {
            let text = fold(text);
            self.0.iter().any(|name| text.contains(name))
        }
    }
}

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
