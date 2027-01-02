use std::ops::Range;

use crate::{
    js::{re, trim},
    links::code,
};

pub const START_MARKER: &str = "<!-- stacks:annotations:start -->";
pub const END_MARKER: &str = "<!-- stacks:annotations:end -->";

pub(crate) fn section(content: &str, (start_marker, end_marker): (&str, &str)) -> Option<Range<usize>> {
    let first = content.find(start_marker)?;
    let end = first + content[first..].find(end_marker)?;
    let start = content[..end].rfind(start_marker)?;
    Some(start..end + end_marker.len())
}

pub fn apply_annotation_block(content: &str, block: &str, heading: &str) -> String {
    apply_block(content, (START_MARKER, END_MARKER), block, heading)
}

pub(crate) fn apply_block(content: &str, markers: (&str, &str), block: &str, heading: &str) -> String {
    let line_end = if block.is_empty() { "" } else { "\n" };
    let wrapped = format!("{}\n{block}{line_end}{}", markers.0, markers.1);
    if let Some(at) = section(content, markers) {
        return format!("{}{wrapped}{}", &content[..at.start], &content[at.end..]);
    }
    let heading = trim(heading);
    if let Some(end) = end_of_heading(content, heading) {
        return format!("{}\n\n{wrapped}{}", &content[..end], &content[end..]);
    }
    let gap = match content {
        "" => "",
        _ if content.ends_with('\n') => "\n",
        _ => "\n\n",
    };
    let heading = if heading.is_empty() { String::new() } else { format!("{heading}\n\n") };
    format!("{content}{gap}{heading}{wrapped}\n")
}

fn end_of_heading(content: &str, heading: &str) -> Option<usize> {
    if heading.is_empty() {
        return None;
    }
    let body = re!(r"^---\r?\n[\s\S]*?\r?\n---\r?\n?").find(content).map_or(0, |properties| properties.end());
    let masked = code::mask(&content[body..]);
    let mut at = body;
    for (line, visible) in content[body..].split('\n').zip(masked.split('\n')) {
        if trim(line) == heading && !trim(visible).is_empty() {
            return Some(at + line.len());
        }
        at += line.len() + 1;
    }
    None
}

pub fn current_annotation_block(content: &str) -> Option<&str> {
    let at = section(content, (START_MARKER, END_MARKER))?;
    Some(trim(&content[at.start + START_MARKER.len()..at.end - END_MARKER.len()]))
}

pub fn heading_level(heading: &str) -> usize {
    re!(r"^(#{1,6})\s").captures(trim(heading)).map_or(0, |m| m[1].len())
}
