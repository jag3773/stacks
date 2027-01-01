use std::ops::Range;

use super::operators::Done;
use super::read::{Edited, TextRead, after, before, ending, line, line_end, rest};

const MOST_TEXT: usize = 4 << 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Register {
    pub text: String,
    pub lines: bool,
}

pub(super) fn copies(text: &str, count: usize) -> String {
    text.repeat(count.min((MOST_TEXT / text.len().max(1)).max(1)))
}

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
        None => lines(text, here.end..here.end, format!("{end}{}", bare(&block)), end.len()),
    })
}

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
        (false, true) => lines(text, range, format!("{end}{block}"), end.len()),
    }
}

fn bare(block: &str) -> &str {
    block.strip_suffix("\r\n").or(block.strip_suffix('\n')).unwrap_or(block)
}

fn characters(text: &dyn TextRead, range: Range<usize>, with: String) -> Done {
    let edited = Edited { base: text, range: range.clone(), with: &with };
    let end = range.start + with.len();
    let cursor = rest(&edited, if with.contains('\n') { range.start } else { before(&edited, end) });
    Done { edit: Some((range, with)), cursor, ..Done::default() }
}

fn lines(text: &dyn TextRead, range: Range<usize>, with: String, skip: usize) -> Done {
    let edited = Edited { base: text, range: range.clone(), with: &with };
    let cursor = line(&edited, range.start + skip).first_mark(&edited);
    Done { edit: Some((range, with)), cursor, ..Done::default() }
}
