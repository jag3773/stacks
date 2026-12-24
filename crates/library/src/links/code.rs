//! Hides code from the search for links.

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
        let fence = ["```", "~~~"].into_iter().find(|f| line.starts_with(f));
        match open {
            Some(mark) => {
                if fence == Some(mark) {
                    open = None;
                }
                blank(&mut out, line);
            }
            // The last line opens nothing: no code follows it.
            None if fence.is_some() && line.ends_with('\n') => {
                open = fence;
                blank(&mut out, line);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// Inline code: as many backticks to close as to open, and no blank line between.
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
            Some((ticks - n, ticks + first + close + n))
        });
        let Some((start, end)) = shorter else {
            out.push_str(mark);
            rest = after;
            continue;
        };
        out.push_str(&rest[..start]);
        let code = &rest[start..end];
        if code.contains("\n\n") {
            out.push_str(code)
        } else {
            blank(&mut out, code)
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}
