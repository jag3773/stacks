//! The words and signs of a Bases expression, each with its place in the text.

use std::ops::Range;

use super::expr::Cmp;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    /// A name. It may hold a `-` between two letters, which Bases reads as a subtraction: `expr`
    /// refuses such a name, `names` still reports it.
    Word(String),
    /// A quoted text, without its quotes and escapes.
    Str(String),
    Num(f64),
    Cmp(Cmp),
    Not,
    And,
    Or,
    Dot,
    Comma,
    Open(char),
    Close(char),
    /// Anything else: arithmetic, a stray sign.
    Other,
}

/// The parts of an expression. `whole` is false when a text does not end or the brackets do not match.
pub(super) struct Tokens {
    pub kinds: Vec<Kind>,
    pub at: Vec<Range<usize>>,
    pub whole: bool,
}

pub(super) fn tokens(expr: &str) -> Tokens {
    let mut out = Tokens { kinds: Vec::new(), at: Vec::new(), whole: true };
    let mut open = Vec::new();
    let mut at = 0;
    while let Some(c) = expr[at..].chars().next() {
        if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        }
        let rest = &expr[at..];
        let sign = |len: usize, kind: Kind| (kind, len);
        let (kind, len) = match c {
            '"' | '\'' => match quoted(rest, c) {
                Some((text, len)) => (Kind::Str(text), len),
                None => {
                    out.whole = false;
                    return out;
                }
            },
            _ if c.is_alphabetic() || c == '_' => {
                let len = word(rest);
                (Kind::Word(rest[..len].to_string()), len)
            }
            '0'..='9' => number(rest),
            '-' if rest[1..].starts_with(|d: char| d.is_ascii_digit()) && !ends_a_value(out.kinds.last()) => {
                match number(&rest[1..]) {
                    (Kind::Num(n), len) => (Kind::Num(-n), len + 1),
                    (other, len) => (other, len + 1),
                }
            }
            _ if rest.starts_with("&&") => sign(2, Kind::And),
            _ if rest.starts_with("||") => sign(2, Kind::Or),
            _ if rest.starts_with("==") => sign(2, Kind::Cmp(Cmp::Eq)),
            _ if rest.starts_with("!=") => sign(2, Kind::Cmp(Cmp::Ne)),
            _ if rest.starts_with(">=") => sign(2, Kind::Cmp(Cmp::Ge)),
            _ if rest.starts_with("<=") => sign(2, Kind::Cmp(Cmp::Le)),
            '>' => sign(1, Kind::Cmp(Cmp::Gt)),
            '<' => sign(1, Kind::Cmp(Cmp::Lt)),
            '!' => sign(1, Kind::Not),
            '.' => sign(1, Kind::Dot),
            ',' => sign(1, Kind::Comma),
            '(' | '[' => {
                open.push(if c == '(' { ')' } else { ']' });
                sign(1, Kind::Open(c))
            }
            ')' | ']' => {
                out.whole &= open.pop() == Some(c);
                sign(1, Kind::Close(c))
            }
            _ => sign(c.len_utf8(), Kind::Other),
        };
        out.kinds.push(kind);
        out.at.push(at..at + len);
        at += len;
    }
    out.whole &= open.is_empty();
    out
}

/// After a value, `-` subtracts.
fn ends_a_value(kind: Option<&Kind>) -> bool {
    matches!(kind, Some(Kind::Word(_) | Kind::Str(_) | Kind::Num(_) | Kind::Close(_)))
}

/// The text that starts `rest` with its quote, and its length there. A backslash keeps the next
/// character as it is.
fn quoted(rest: &str, quote: char) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut chars = rest.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => text.push(chars.next()?.1),
            c if c == quote => return Some((text, at + c.len_utf8())),
            c => text.push(c),
        }
    }
    None
}

fn word(rest: &str) -> usize {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let mut chars = rest.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !part(c) && !(c == '-' && chars.peek().is_some_and(|(_, next)| part(*next))) {
            return at;
        }
    }
    rest.len()
}

fn number(rest: &str) -> (Kind, usize) {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut len = digits(rest);
    if let Some(decimals) = rest[len..].strip_prefix('.').map(digits).filter(|n| *n > 0) {
        len += 1 + decimals;
    }
    (rest[..len].parse().map_or(Kind::Other, Kind::Num), len)
}
