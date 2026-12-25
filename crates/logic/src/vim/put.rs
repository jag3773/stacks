//! The register, and putting its text back with `p` and `P`.

use std::ops::Range;

use super::operators::Done;
use super::read::{Edited, TextRead, after, before, ending, line, line_end, rest};

/// The most text a count may write: `99999p` is a slip of the finger.
const MOST_TEXT: usize = 4 << 20;

/// Text taken by a deletion or a yank. Whole lines end with their line break.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Register {
    pub text: String,
    pub lines: bool,
}

/// `text`, `count` times, within reason.
pub(super) fn copies(text: &str, count: usize) -> String {
    text.repeat(count.min((MOST_TEXT / text.len().max(1)).max(1)))
}

/// `p`, or `P` when `before`.
pub(super) fn put(register: &Register, before: bool, text: &dyn TextRead, at: usize, count: usize) -> Option<Done> {
    if register.text.is_empty() {
        return None;
    }
    let here = line(text, at);
    let end = line_end(text, at);
    let block = copies(&ending(&register.text, end), count);
    Some(match here.next {
        _ if !register.lines => {
            let at = if before { at } else { after(text, at) };
            characters(text, at..at, block)
        }
        _ if before => lines(text, here.start..here.start, block, 0),
        Some(next) => lines(text, next..next, block, 0),
        // Below the last line, the line break goes first.
        None => lines(text, here.end..here.end, format!("{end}{}", bare(&block)), end.len()),
    })
}

/// `p` over a selection: the register takes the place of `range`, which is whole lines when `by_line`.
pub(super) fn replace(
    register: &Register,
    text: &dyn TextRead,
    range: Range<usize>,
    by_line: bool,
    count: usize,
) -> Done {
    let end = line_end(text, range.start);
    let register_text = ending(&register.text, end);
    let block = copies(&register_text, count);
    match (by_line, register.lines) {
        (true, true) => lines(text, range, bare(&block).to_string(), 0),
        (true, false) => {
            lines(text, range, copies(&format!("{register_text}{end}"), count).trim_end_matches(['\r', '\n']).into(), 0)
        }
        (false, false) => characters(text, range, block),
        // Whole lines in the middle of one: it is cut in two around them.
        (false, true) => lines(text, range, format!("{end}{block}"), end.len()),
    }
}

/// Whole lines without their last line break.
fn bare(block: &str) -> &str {
    block.strip_suffix("\r\n").or(block.strip_suffix('\n')).unwrap_or(block)
}

/// The cursor goes to the last character written, or to the first when there are several lines.
fn characters(text: &dyn TextRead, range: Range<usize>, with: String) -> Done {
    let edited = Edited { base: text, range: range.clone(), with: &with };
    let end = range.start + with.len();
    let cursor = rest(&edited, if with.contains('\n') { range.start } else { before(&edited, end) });
    Done { edit: Some((range, with)), cursor, ..Done::default() }
}

/// The cursor goes to the first mark of the line `skip` bytes into what is written.
fn lines(text: &dyn TextRead, range: Range<usize>, with: String, skip: usize) -> Done {
    let edited = Edited { base: text, range: range.clone(), with: &with };
    let cursor = line(&edited, range.start + skip).first_mark(&edited);
    Done { edit: Some((range, with)), cursor, ..Done::default() }
}
