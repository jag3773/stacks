pub(super) fn tag_len(rest: &str) -> Option<usize> {
    let name = rest.strip_prefix('#')?;
    if name.starts_with(['\u{fe0f}', '\u{20e3}']) {
        return None;
    }
    let len = name.find(|c| !is_tag_char(c)).unwrap_or(name.len());
    name[..len].contains(|c: char| !c.is_ascii_digit()).then_some(len + 1)
}

fn is_tag_char(c: char) -> bool {
    match c {
        '_' | '-' | '/' => true,
        _ if c.is_alphanumeric() => true,
        _ if c.is_ascii() || c.is_whitespace() || c.is_control() => false,
        '\u{200d}' => true,
        '«' | '»' | '¡' | '¿' | '·' | '§' | '¶' => false,
        '\u{2000}'..='\u{206f}' | '\u{2e00}'..='\u{2e7f}' | '\u{3000}'..='\u{303f}' | '\u{ff00}'..='\u{ff65}' => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_letters_and_more_than_digits() {
        for (text, tag) in [
            ("#a b", "#a"),
            ("#a/b-c_d.", "#a/b-c_d"),
            ("#1a", "#1a"),
            ("#Cafe\u{301}, x", "#Cafe\u{301}"),
            ("#café»", "#café"),
            ("#📚books", "#📚books"),
            ("#标签，x", "#标签"),
        ] {
            assert_eq!(tag_len(text).map(|n| &text[..n]), Some(tag));
        }
        for text in ["#", "# a", "#1984", "##a", "#\u{fe0f}\u{20e3}", "a", "#…"] {
            assert_eq!(tag_len(text), None, "{text}");
        }
    }
}
