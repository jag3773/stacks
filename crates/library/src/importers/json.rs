//! JSON from other programs: read as JavaScript reads it, and by pieces when it is broken.

use logic::lang::tr;
use serde_json::{Map, Value};

use super::record::{Diagnostic, fill};

/// Records whose end is not found before the search for it is given up: each one reads the rest of the file.
const MOST_UNCLOSED: usize = 20;

/// The value of a JSON text. Half of a character written `\ud83d` alone, which JavaScript lets through, is
/// read as the replacement character that it would be in a file.
pub(crate) fn parse(text: &str) -> Result<Value, serde_json::Error> {
    serde_json::from_str(text).or_else(|e| match mend_surrogates(text) {
        Some(mended) => serde_json::from_str(&mended),
        None => Err(e),
    })
}

/// The text without lone halves; `None` when it has none.
fn mend_surrogates(text: &str) -> Option<String> {
    let unit = |at: usize| {
        let hex = text.get(at..)?.strip_prefix("\\u")?.get(..4)?;
        u16::from_str_radix(hex, 16).ok()
    };
    let (mut out, mut copied, mut at) = (String::new(), 0, 0);
    while let Some(found) = text[at..].find('\\') {
        at += found;
        match (unit(at), unit(at + 6)) {
            (Some(0xd800..0xdc00), Some(0xdc00..0xe000)) => at += 12,
            (Some(0xd800..0xe000), _) => {
                out.push_str(&text[copied..at]);
                out.push_str("\\ufffd");
                at += 6;
                copied = at;
            }
            // The escaped character may be a `\` itself.
            _ => at += 1 + text[at + 1..].chars().next().map_or(0, char::len_utf8),
        }
    }
    (copied > 0).then(|| out + &text[copied..])
}

/// The objects of a list that is not valid JSON as a whole, and what is wrong with the others. `None` when
/// the text is not a list, or none of its objects can be read.
pub(crate) fn salvage(text: &str) -> Option<(Vec<Value>, Vec<Diagnostic>)> {
    let start = text.find(|c: char| !c.is_whitespace())?;
    let mut at = start + text[start..].strip_prefix('[').map(|_| 1)?;
    let (mut items, mut diagnostics, mut unclosed) = (Vec::new(), Vec::new(), 0);
    // Counted as the text is read, so that the whole stays linear.
    let (mut line, mut counted) = (1, 0);
    // After a record that is not closed, what looks like the next one may be a part of it, such as a name.
    let mut doubtful = false;
    while let Some(skipped) = text[at..].find(|c: char| !c.is_whitespace() && c != ',') {
        at += skipped;
        if text[at..].starts_with(']') && !doubtful {
            break;
        }
        line += text[counted..at].matches('\n').count();
        counted = at;
        let end = end_of_value(text, at);
        let read = end.map(|end| parse(&text[at..end]));
        match read {
            Some(Ok(item)) if !doubtful || item.as_object().is_some_and(is_record) => {
                doubtful = false;
                items.push(item);
            }
            Some(Ok(_)) => {}
            // The rest of the record that is not closed, which is named already.
            Some(Err(_)) if doubtful && !text[at..].starts_with('{') => {}
            _ => {
                let label = fill(tr("line {}", "ligne {}"), &[&line.to_string()]);
                let problem = match end {
                    Some(_) => tr("not valid JSON; skipped", "JSON non valide ; ignorée"),
                    None => tr("the record isn't closed; skipped", "la référence n'est pas fermée ; ignorée"),
                };
                diagnostics.push(Diagnostic::new(label, problem));
            }
        }
        at = match end {
            // A bracket that closes nothing is passed over.
            Some(end) => end.max(at + 1),
            None => {
                unclosed += 1;
                doubtful = true;
                match next_line_like(text, at).filter(|_| unclosed < MOST_UNCLOSED) {
                    Some(next) => next,
                    None => {
                        let label = fill(tr("line {}", "ligne {}"), &[&line.to_string()]);
                        let problem =
                            tr("nothing after this line could be read", "rien n'a pu être lu après cette ligne");
                        diagnostics.push(Diagnostic::new(label, problem));
                        break;
                    }
                }
            }
        };
    }
    (!items.is_empty()).then_some((items, diagnostics))
}

fn is_record(item: &Map<String, Value>) -> bool {
    item.contains_key("id") || item.contains_key("type") || item.contains_key("citation-key")
}

/// The end of the value that starts at `at`: where its brackets are closed, or the comma after it.
fn end_of_value(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut quoted, mut i) = (0usize, false, at);
    while let Some(b) = bytes.get(i) {
        match b {
            b'\\' if quoted => i += 1,
            b'"' => quoted = !quoted,
            // A text of JSON holds no line end: a quote is missing before it.
            b'\n' => quoted = false,
            _ if quoted => {}
            b'{' | b'[' => depth += 1,
            // The bracket of the list closes no record: one of the record's own is missing.
            b']' if depth == 1 && bytes[at] == b'{' => return None,
            b'}' | b']' if depth <= 1 => return Some(i + depth),
            b'}' | b']' => depth -= 1,
            b',' if depth == 0 => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// The next line that opens an object, indented as the line of `at` is.
fn next_line_like(text: &str, at: usize) -> Option<usize> {
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    // The first record may be on the line of the list's own bracket.
    let indent = text[start..at].trim_start_matches('[');
    if !indent.chars().all(char::is_whitespace) {
        return None;
    }
    let opening = format!("\n{indent}{{");
    text[at..].find(&opening).map(|found| at + found + 1 + indent.len())
}
