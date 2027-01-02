use crate::js::{is_space, re, trim};

const LONGEST: usize = 4096;

const DEEPEST: usize = 32;

pub fn read(text: &str, from: usize) -> Option<(String, usize)> {
    let text = &text[..text.floor_char_boundary(from + LONGEST)];
    strict(text, from).or_else(|| loose(text, from))
}

struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn skip_blanks(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.at += 1;
        }
    }

    fn unescaped(&mut self) -> Option<(char, bool)> {
        let c = self.next()?;
        match self.peek() {
            Some(escaped) if c == '\\' && escaped.is_ascii_punctuation() => {
                self.at += 1;
                Some((escaped, true))
            }
            _ => Some((c, false)),
        }
    }
}

fn strict(text: &str, from: usize) -> Option<(String, usize)> {
    let mut cursor = Cursor { text, at: from };
    cursor.skip_blanks();
    let mut dest = String::new();
    if cursor.peek() == Some('<') {
        cursor.at += 1;
        loop {
            match cursor.unescaped()? {
                ('>', false) => break,
                ('\n' | '<', false) => return None,
                (c, _) => dest.push(c),
            }
        }
    } else {
        let mut depth = 0;
        while let Some(c) = cursor.peek().filter(|c| !is_space(*c) && !(*c == ')' && depth == 0)) {
            let escaped = cursor.unescaped()?.0;
            match c {
                '(' if depth == DEEPEST => return None,
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            dest.push(escaped);
        }
        if depth > 0 {
            return None;
        }
    }
    let after = cursor.at;
    cursor.skip_blanks();
    if cursor.at > after && matches!(cursor.peek(), Some('"' | '\'' | '(')) {
        skip_title(&mut cursor)?;
        cursor.skip_blanks();
    }
    (cursor.next() == Some(')')).then_some((dest, cursor.at))
}

fn skip_title(cursor: &mut Cursor) -> Option<()> {
    let open = cursor.next()?;
    let close = if open == '(' { ')' } else { open };
    loop {
        match cursor.next()? {
            c if c == close => return Some(()),
            '\n' => return None,
            '(' if open == '(' => return None,
            '\\' => cursor.next().map(|_| ())?,
            _ => {}
        }
    }
}

fn loose(text: &str, from: usize) -> Option<(String, usize)> {
    let mut depth = 0;
    for (i, c) in text[from..].char_indices() {
        match c {
            '\n' => return None,
            '(' if depth == DEEPEST => return None,
            '(' => depth += 1,
            ')' if depth == 0 => {
                let inside = &text[from..from + i];
                let dest = re!(r#"\s+(?:"[^"]*"|'[^']*')\s*$"#).replace(inside, "");
                let dest = trim(&dest);
                return (!dest.is_empty()).then(|| (dest.to_string(), from + i + 1));
            }
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}
