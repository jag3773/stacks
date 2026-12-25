//! The bibliography written in a note, between two markers, so that it can be written again once the note cites
//! something else. The plugin does not know them: it leaves them, as Obsidian does, as comments.

use std::borrow::Cow;

use logic::lang::tr;

use crate::annotations::{apply_block, section};

const MARKERS: (&str, &str) = ("<!-- stacks:bibliography:start -->", "<!-- stacks:bibliography:end -->");

/// The note with this bibliography, in Markdown: in place of the one it has, or at its end under a heading.
pub fn write_bibliography(note: &str, bibliography: &str) -> String {
    let heading = tr("## Bibliography", "## Bibliographie");
    // Between the markers and the entries, a blank line: a comment would take in the line after it.
    apply_block(note, MARKERS, &format!("\n{}\n", bibliography.trim()), heading)
}

/// The note without its bibliography: what it says is not something the note cites.
pub fn without_bibliography(note: &str) -> Cow<'_, str> {
    match section(note, MARKERS) {
        Some(at) => Cow::Owned(format!("{}{}", &note[..at.start], &note[at.end..])),
        None => Cow::Borrowed(note),
    }
}
