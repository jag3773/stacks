//! LaTeX as plain text.

use unicode_normalization::UnicodeNormalization;

use crate::js::{collapse_space, is_space};

/// Arguments inside arguments, at most: `\emph{\emph{…}}`. Deeper ones are read as if their braces were not
/// there, so that a hostile file ends neither the stack nor the patience.
const DEEPEST: usize = 40;

/// The combining character of an accent command.
fn accent_mark(command: char) -> Option<char> {
    Some(match command {
        '\'' => '\u{301}',
        '`' => '\u{300}',
        '^' => '\u{302}',
        '"' => '\u{308}',
        '~' => '\u{303}',
        '=' => '\u{304}',
        '.' => '\u{307}',
        'u' => '\u{306}',
        'v' => '\u{30c}',
        'H' => '\u{30b}',
        'c' => '\u{327}',
        'k' => '\u{328}',
        'r' => '\u{30a}',
        'd' => '\u{323}',
        'b' => '\u{331}',
        't' => '\u{361}',
        _ => return None,
    })
}

/// The text of a command that is a character.
fn symbol(command: &str) -> Option<&'static str> {
    Some(match command {
        "ss" => "ß",
        "SS" => "SS",
        "ae" => "æ",
        "AE" => "Æ",
        "oe" => "œ",
        "OE" => "Œ",
        "o" => "ø",
        "O" => "Ø",
        "l" => "ł",
        "L" => "Ł",
        "aa" => "å",
        "AA" => "Å",
        "i" => "ı",
        "j" => "ȷ",
        "dh" => "ð",
        "DH" => "Ð",
        "th" => "þ",
        "TH" => "Þ",
        "ng" => "ŋ",
        "NG" => "Ŋ",
        "dj" => "đ",
        "DJ" => "Đ",
        "textendash" => "–",
        "textemdash" => "—",
        "textquoteright" => "’",
        "textquoteleft" => "‘",
        "textquotedblleft" => "“",
        "textquotedblright" => "”",
        "textellipsis" | "ldots" | "dots" => "…",
        "textregistered" => "®",
        "texttrademark" => "™",
        "textcopyright" | "copyright" => "©",
        "textdegree" => "°",
        "textsection" | "S" => "§",
        "P" => "¶",
        "pounds" => "£",
        "euro" | "texteuro" => "€",
        "textbackslash" => "\\",
        "textasciitilde" => "~",
        "textasciicircum" => "^",
        "textunderscore" => "_",
        "textbar" => "|",
        "textless" => "<",
        "textgreater" => ">",
        "guillemotleft" => "«",
        "guillemotright" => "»",
        "quad" | "qquad" => " ",
        "LaTeX" => "LaTeX",
        "TeX" => "TeX",
        "BibTeX" => "BibTeX",
        "alpha" | "textalpha" => "α",
        "beta" | "textbeta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "mu" | "textmu" => "μ",
        "pi" => "π",
        "sigma" => "σ",
        "lambda" => "λ",
        "omega" => "ω",
        "times" => "×",
        "pm" => "±",
        "leq" => "≤",
        "geq" => "≥",
        "infty" => "∞",
        _ => return None,
    })
}

/// LaTeX as Unicode text on one line: accents and symbols converted, formatting and braces removed.
pub fn decode_latex(s: &str) -> String {
    decode(s, 0)
}

fn decode(s: &str, depth: usize) -> String {
    let mut reader = Reader { s, at: 0, depth };
    let mut out = String::with_capacity(s.len());
    while let Some(c) = reader.peek() {
        if c == '\\' {
            reader.command(&mut out);
            continue;
        }
        let rest = reader.rest();
        let ligature = [("---", "—"), ("--", "–"), ("``", "“"), ("''", "”")];
        if let Some((written, shown)) = ligature.into_iter().find(|(written, _)| rest.starts_with(written)) {
            out.push_str(shown);
            reader.at += written.len();
            continue;
        }
        match c {
            '{' | '}' | '$' => {}
            '~' => out.push(' '),
            _ => out.push(c),
        }
        reader.at += c.len_utf8();
    }
    collapse_space(&out.nfc().collect::<String>())
}

struct Reader<'a> {
    s: &'a str,
    at: usize,
    /// How many arguments this text is inside of.
    depth: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn skip_space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\n', '\r']).len();
    }

    /// The letters at the reader.
    fn letters(&mut self) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    /// The text of the `{group}` at the reader, or nothing when there is none.
    fn group(&mut self) -> Option<String> {
        if self.depth >= DEEPEST || self.peek() != Some('{') {
            return None;
        }
        let bytes = self.s.as_bytes();
        let (start, mut end, mut open) = (self.at + 1, self.at, 0);
        while end < bytes.len() {
            match bytes[end] {
                b'\\' => end += 1,
                b'{' => open += 1,
                b'}' => open -= 1,
                _ => {}
            }
            if open == 0 {
                break;
            }
            end += 1;
        }
        let end = end.min(bytes.len());
        self.at = (end + 1).min(bytes.len());
        Some(decode(&self.s[start..end], self.depth + 1))
    }

    /// What an accent goes on: a group, a command such as `\i`, or the next character.
    fn argument(&mut self) -> String {
        self.skip_space();
        if let Some(group) = self.group() {
            return group;
        }
        if let Some(after) = self.rest().strip_prefix('\\')
            && after.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            self.at += 1;
            return match self.letters() {
                "i" => "i",
                "j" => "j",
                command => symbol(command).unwrap_or_default(),
            }
            .to_string();
        }
        self.next().map(String::from).unwrap_or_default()
    }

    fn accent(&mut self, mark: char, out: &mut String) {
        let argument = self.argument();
        let base = match argument.as_str() {
            "ı" => "i",
            "ȷ" => "j",
            other => other,
        };
        let mut chars = base.chars();
        if let Some(first) = chars.next() {
            out.extend([first, mark]);
            out.push_str(chars.as_str());
        }
    }

    /// The command at the reader, from its backslash.
    fn command(&mut self, out: &mut String) {
        self.at += 1;
        let name = self.letters();
        if name.is_empty() {
            match self.next() {
                Some(c @ ('&' | '%' | '$' | '#' | '_' | '{' | '}')) => out.push(c),
                Some('\\' | ' ' | ',') => out.push(' '),
                Some(c) => {
                    // `\-`, a place to hyphenate, and what is not known are dropped.
                    if let Some(mark) = accent_mark(c) {
                        self.accent(mark, out);
                    }
                }
                None => {}
            }
            return;
        }
        if name.len() == 1
            && let Some(mark) = name.chars().next().and_then(accent_mark)
        {
            return self.accent(mark, out);
        }
        if let Some(text) = symbol(name) {
            // A command takes the space after it; `{}` is there only to end it.
            let rest = self.rest();
            self.at += if rest.starts_with("{}") { 2 } else { usize::from(rest.starts_with(' ')) };
            return out.push_str(text);
        }
        self.skip_space();
        match name {
            "href" => {
                if self.group().is_some() {
                    self.skip_space();
                }
                out.push_str(&self.group().unwrap_or_default());
            }
            // These go with their argument.
            "cite" | "ref" | "label" | "footnote" | "index" => drop(self.group()),
            // `\emph{x}`, `\url{x}` and commands not known: the argument stays.
            _ => out.push_str(&self.group().unwrap_or_default()),
        }
    }
}

/// A space, or the `~` that ties two words.
pub(super) fn is_word_space(c: char) -> bool {
    c == '~' || is_space(c)
}
