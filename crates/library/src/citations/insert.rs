//! Where a citation goes in the line being written.

use crate::{
    cite::{CiteChoice, append_to_pandoc, format_cite, pandoc_citation_at},
    settings::CiteFormat,
};

/// One text to insert in the line, and where the cursor goes after it. Both places are in bytes of the
/// line; the cursor's counts the text inserted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insertion {
    pub at: usize,
    pub text: String,
    pub cursor: usize,
    /// How much of the line after `at` the text replaces.
    pub replaced: usize,
}

/// What to insert for these sources, the cursor being at `at`. Inside a Pandoc citation (`[@a]`) they join
/// it (`[@a; @b]`) instead of starting another.
pub fn insertion(line: &str, at: usize, choices: &[CiteChoice], format: CiteFormat) -> Insertion {
    let inside = if format == CiteFormat::Wikilink { None } else { pandoc_citation_at(line, at) };
    let Some((_, end)) = inside.filter(|_| !choices.is_empty()) else {
        let text = format_cite(choices, format);
        return Insertion { at, cursor: at + text.len(), text, replaced: 0 };
    };
    let mut text = append_to_pandoc(choices) + "]";
    if format == CiteFormat::Both {
        let bare: Vec<CiteChoice> = choices.iter().map(|c| CiteChoice { locator: None, ..c.clone() }).collect();
        text = format!("{text} {}", format_cite(&bare, CiteFormat::Wikilink));
    }
    // The closing bracket is written again, so that the links after it are part of one change to undo.
    Insertion { at: end, cursor: end + text.len(), text, replaced: 1 }
}
