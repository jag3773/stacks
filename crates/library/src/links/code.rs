use crate::js::{re, trim};

pub fn fence_opened(line: &str) -> Option<&str> {
    let c = re!(r"^\x{feff}? {0,3}(`{3,}|~{3,})(.*)").captures(line)?;
    let (mark, info) = (c.get(1)?.as_str(), &c[2]);
    (mark.starts_with('~') || !info.contains('`')).then_some(mark)
}

pub fn closes_fence(mark: &str, line: &str) -> bool {
    let line = line.strip_prefix("   ").or(line.strip_prefix("  ")).or(line.strip_prefix(' ')).unwrap_or(line);
    line.starts_with(mark) && trim(line.trim_start_matches(&mark[..1])).is_empty()
}

pub fn mask(text: &str) -> String {
    mask_inline(&mask_fences(text))
}

fn blank(out: &mut String, code: &str) {
    out.extend(code.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }));
}

fn mask_fences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut open: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        if let Some(mark) = open {
            open = Some(mark).filter(|mark| !closes_fence(mark, line.trim_start()));
            blank(&mut out, line);
            continue;
        }
        open = fence_opened(line).filter(|_| line.ends_with('\n'));
        if open.is_some() { blank(&mut out, line) } else { out.push_str(line) }
    }
    out
}

fn ends_paragraph(text: &str) -> bool {
    re!(r"\n[ \t>]*(?:\r?\n|#{1,6}[ \t]|[-*+][ \t]|\d{1,9}[.)][ \t]|\|)").is_match(text)
}

fn mask_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('`') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let ticks = rest.len() - rest.trim_start_matches('`').len();
        let (mark, after) = rest.split_at(ticks);
        let first = after.chars().next().filter(|c| *c != '\n').map_or(0, char::len_utf8);
        let shorter = (1..=ticks).rev().find_map(|n| {
            let close = (first > 0).then(|| after[first..].find(&mark[..n]))??;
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
