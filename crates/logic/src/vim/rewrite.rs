use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::read::{Line, TextRead, line_after};
use crate::markdown::INDENT;

pub(super) fn shift(block: &str, right: bool, times: usize) -> String {
    let times = times.min(40);
    let shifted = block.split('\n').map(|l| {
        if right {
            return if l.trim_end_matches('\r').is_empty() { l.to_string() } else { INDENT.repeat(times) + l };
        }
        let mut l = l;
        for _ in 0..times {
            let spaces = l.bytes().take(INDENT.len()).take_while(|&b| b == b' ').count();
            l = l.strip_prefix('\t').unwrap_or(&l[spaces..]);
        }
        l.to_string()
    });
    shifted.collect::<Vec<_>>().join("\n")
}

pub(super) fn toggle(s: &str) -> String {
    let one = |c: char, mut other: Box<dyn Iterator<Item = char>>| match (other.next(), other.next()) {
        (Some(o), None) => o,
        _ => c,
    };
    s.chars()
        .map(|c| match c {
            c if c.is_lowercase() => one(c, Box::new(c.to_uppercase())),
            c if c.is_uppercase() => one(c, Box::new(c.to_lowercase())),
            c => c,
        })
        .collect()
}

pub(super) fn fill(s: &str, c: char) -> String {
    s.graphemes(true).map(|g| if matches!(g, "\n" | "\r\n") { g.to_string() } else { c.to_string() }).collect()
}

pub(super) fn join(text: &dyn TextRead, first: Line, more: usize) -> (Range<usize>, String, usize) {
    let mut with = String::new();
    let mut cursor = first.end;
    let mut tail = text.slice(first.start..first.end).chars().next_back();
    let mut last = first;
    for _ in 0..more {
        let Some(next) = line_after(text, last) else { break };
        let body = next.body(text);
        let body = body.trim_start_matches([' ', '\t']);
        cursor = first.end + with.len();
        if !body.is_empty() && !body.starts_with(')') && !matches!(tail, None | Some(' ' | '\t')) {
            with.push(' ');
        }
        with += body;
        tail = body.chars().next_back().or(tail.map(|_| '\n'));
        last = next;
    }
    (first.end..last.end, with, cursor)
}
