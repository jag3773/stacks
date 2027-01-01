use std::borrow::Cow;

use logic::lang::tr;

use crate::annotations::{apply_block, section};

const MARKERS: (&str, &str) = ("<!-- stacks:bibliography:start -->", "<!-- stacks:bibliography:end -->");

pub fn write_bibliography(note: &str, bibliography: &str) -> String {
    let heading = tr("## Bibliography", "## Bibliographie");
    apply_block(note, MARKERS, &format!("\n{}\n", bibliography.trim()), heading)
}

pub fn without_bibliography(note: &str) -> Cow<'_, str> {
    match section(note, MARKERS) {
        Some(at) => Cow::Owned(format!("{}{}", &note[..at.start], &note[at.end..])),
        None => Cow::Borrowed(note),
    }
}
