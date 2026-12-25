//! Hides code from the search for links.

use crate::js::{re, trim};

/// The marks of a line that opens a block of code. A line such as "```x``` is code" opens none.
pub fn fence_opened(line: &str) -> Option<&str> {
    // A byte-order mark may come before the first line of a note.
    let c = re!(r"^\x{feff}? {0,3}(`{3,}|~{3,})(.*)").captures(line)?;
    let (mark, info) = (c.get(1)?.as_str(), &c[2]);
    (mark.starts_with('~') || !info.contains('`')).then_some(mark)
}

/// The line closes the block those marks opened: as many of them at least, and nothing else.
pub fn closes_fence(mark: &str, line: &str) -> bool {
    let line = line.strip_prefix("   ").or(line.strip_prefix("  ")).or(line.strip_prefix(' ')).unwrap_or(line);
    line.starts_with(mark) && trim(line.trim_start_matches(&mark[..1])).is_empty()
}

/// The text with its code blocks and inline code blanked: spaces take their place, byte for byte, and
/// line ends stay.
pub fn mask(text: &str) -> String {
    mask_inline(&mask_fences(text))
}

fn blank(out: &mut String, code: &str) {
    out.extend(code.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }));
}

/// Fenced blocks, from their opening line to their closing one, or to the end of the text.
fn mask_fences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut open: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        if let Some(mark) = open {
            // Whatever its indent: a block taken for open hides every link to the end of the note.
            open = Some(mark).filter(|mark| !closes_fence(mark, line.trim_start()));
            blank(&mut out, line);
            continue;
        }
        // The last line opens nothing: no code follows it.
        open = fence_opened(line).filter(|_| line.ends_with('\n'));
        if open.is_some() { blank(&mut out, line) } else { out.push_str(line) }
    }
    out
}

/// A blank line, or one that starts a heading, an item of a list or a row of a table.
fn ends_paragraph(text: &str) -> bool {
    re!(r"\n[ \t>]*(?:\r?\n|#{1,6}[ \t]|[-*+][ \t]|\d{1,9}[.)][ \t]|\|)").is_match(text)
}

/// Inline code: as many backticks to close as to open, in one paragraph.
fn mask_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('`') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let ticks = rest.len() - rest.trim_start_matches('`').len();
        let (mark, after) = rest.split_at(ticks);
        let first = after.chars().next().filter(|c| *c != '\n').map_or(0, char::len_utf8);
        // Without its closing, a run of three may still hold one of two: try again from the next tick.
        let shorter = (1..=ticks).rev().find_map(|n| {
            let close = (first > 0).then(|| after[first..].find(&mark[..n]))??;
            // The mark is then a mark alone, and the next one may open code of its own.
            let inside = &after[..first + close];
            if inside.contains('\n') && ends_paragraph(inside) {
                return None;
            }
            Some((ticks - n, ticks + first + close + n))
        });
        let Some((start, end)) = shorter else {
            out.push_str(mark);
            rest = after;
            continue;
        };
        out.push_str(&rest[..start]);
        blank(&mut out, &rest[start..end]);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}
