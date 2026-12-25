//! Where the code blocks of a note are. CommonMark's fences: three marks or more, "`" or `~`, closed by a line
//! of the same marks, at least as many, and nothing else. In a quote or a list item too.

use std::ops::Range;

/// A closed code block, by the bytes of its two fence lines, their `\n` included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub open: Range<usize>,
    pub close: Range<usize>,
}

/// A line that could open a block, close one, or both.
struct Mark {
    line: Range<usize>,
    /// `>` before it.
    quotes: usize,
    sign: u8,
    count: usize,
    /// Only marks: it can close a block.
    closes: bool,
}

/// The code blocks of `text`, in order. One rule for the whole app: a fence opens a block only if its closing
/// line follows, so a stray one opens nothing and what follows it stays text.
pub(super) fn blocks(text: &str) -> Vec<Block> {
    if !text.contains("```") && !text.contains("~~~") {
        return Vec::new();
    }
    let marks = marks(text);
    let mut blocks = Vec::new();
    // Openers that found no closing line: as many marks or more, further down, find none either.
    let mut stray: Vec<(u8, usize, usize, usize)> = Vec::new();
    let mut quote = (0, 0);
    let mut i = 0;
    while let Some(open) = marks.get(i) {
        i += 1;
        // A quote ends its blocks.
        if open.quotes > 0 && (quote.0 != open.quotes || quote.1 <= open.line.start) {
            quote = (open.quotes, quote_end(text, open.line.end, open.quotes));
            stray.retain(|(_, quotes, ..)| *quotes == 0);
        }
        let limit = if open.quotes > 0 { quote.1 } else { text.len() };
        let lost = |&(sign, quotes, end, count): &(u8, usize, usize, usize)| {
            (sign, quotes, end) == (open.sign, open.quotes, limit) && open.count >= count
        };
        if stray.iter().any(lost) {
            continue;
        }
        let closes = |m: &Mark| m.closes && (m.sign, m.quotes) == (open.sign, open.quotes) && m.count >= open.count;
        match marks[i..].iter().take_while(|m| m.line.start < limit).position(closes) {
            Some(n) => {
                blocks.push(Block { open: open.line.clone(), close: marks[i + n].line.clone() });
                i += n + 1;
            }
            None => stray.push((open.sign, open.quotes, limit, open.count)),
        }
    }
    blocks
}

fn marks(text: &str) -> Vec<Mark> {
    let (mut at, mut marks) = (0, Vec::new());
    for whole in text.split_inclusive('\n') {
        let line = at..at + whole.len();
        at = line.end;
        let (quotes, rest) = quoted(whole);
        let Some(first) = rest.bytes().next() else { continue };
        let item = matches!(first, b'-' | b'*' | b'+' | b'0'..=b'9');
        if !matches!(first, b'`' | b'~') && !item {
            continue;
        }
        let rest = if item { after_item(rest) } else { rest };
        let Some(sign) = rest.bytes().next().filter(|c| matches!(c, b'`' | b'~')) else { continue };
        let count = rest.bytes().take_while(|c| *c == sign).count();
        let info = rest[count..].trim();
        // "```a```" is code in a line.
        if count >= 3 && !(sign == b'`' && info.contains('`')) {
            marks.push(Mark { line, quotes, sign, count, closes: !item && info.is_empty() });
        }
    }
    marks
}

/// The line has the marks of a fence, at its start. "```a```" is code in a line, not a fence.
pub(super) fn is_mark(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("~~~") || line.starts_with("```") && !line.trim_start_matches('`').contains('`')
}

/// The `>` at the start of a line, and what follows them.
pub(super) fn quoted(line: &str) -> (usize, &str) {
    let (mut quotes, mut rest) = (0, line.trim_start_matches([' ', '\t']));
    while let Some(inside) = rest.strip_prefix('>') {
        quotes += 1;
        rest = inside.trim_start_matches([' ', '\t']);
    }
    (quotes, rest)
}

/// What follows the marks of list items (`- `, `1. `), if there are any.
fn after_item(mut rest: &str) -> &str {
    loop {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let mark = if digits > 0 { &['.', ')'][..] } else { &['-', '*', '+'][..] };
        let Some(after) = rest[digits..].strip_prefix(mark).filter(|a| a.starts_with([' ', '\t'])) else { return rest };
        rest = after.trim_start_matches([' ', '\t']);
    }
}

/// Where the first line from `at` with fewer than `quotes` marks starts.
fn quote_end(text: &str, mut at: usize, quotes: usize) -> usize {
    for line in text[at..].split_inclusive('\n') {
        if quoted(line).0 < quotes {
            break;
        }
        at += line.len();
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of each block, fences included, by their numbers.
    fn found(text: &str) -> Vec<(usize, usize)> {
        let line = |at: usize| text[..at].matches('\n').count();
        blocks(text).iter().map(|b| (line(b.open.start), line(b.close.start))).collect()
    }

    #[test]
    fn a_block_closes_with_its_own_marks() {
        assert_eq!(found("a\n```\nb\n```\nc"), [(1, 3)]);
        assert_eq!(found("~~~\n```\n~~~"), [(0, 2)]);
        assert_eq!(found("````md\n```\nx\n```\n````\n"), [(0, 4)]);
        assert_eq!(found("```\n`````"), [(0, 1)]);
        // A language never closes a block, nor does code in a line open one.
        assert_eq!(found("```\n```rust\n```"), [(0, 2)]);
        assert_eq!(found("```a```\n```\nb\n```"), [(1, 3)]);
        assert_eq!(found("  ```\n\tx\n  ```  \r\n"), [(0, 2)]);
    }

    #[test]
    fn a_stray_fence_opens_nothing() {
        for text in ["", "```", "a\n```\nb", "~~~\n```", "````\n```", "``\n``"] {
            assert_eq!(found(text), [], "{text:?}");
        }
        assert_eq!(found("````\n```\nb\n```"), [(1, 3)]);
        assert_eq!(found("```\na\n```\n```\nb"), [(0, 2)]);
    }

    #[test]
    fn quotes_and_items_hold_blocks() {
        assert_eq!(found("> ```\n> a\n> ```"), [(0, 2)]);
        // The quote ends before the closing line: nothing was open.
        assert_eq!(found("> ```\n> a\n\n```\nb\n```"), [(3, 5)]);
        assert_eq!(found("```\n> ```\n```"), [(0, 2)]);
        assert_eq!(found("- ```\n  a\n  ```\n1. ```\n   b\n   ```\n"), [(0, 2), (3, 5)]);
        assert_eq!(found("- ```\n- ```"), []);
    }

    #[test]
    fn many_stray_fences_cost_little() {
        let text = "```a\n> ~~~b\n".repeat(50_000);
        let start = std::time::Instant::now();
        assert!(blocks(&text).is_empty());
        assert!(start.elapsed().as_secs() < 5);
    }
}
