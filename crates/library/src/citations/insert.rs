use crate::{
    cite::{CiteChoice, append_to_pandoc, format_cite, pandoc_citation_at},
    settings::CiteFormat,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insertion {
    pub at: usize,
    pub text: String,
    pub cursor: usize,
    pub replaced: usize,
}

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
    Insertion { at: end, cursor: end + text.len(), text, replaced: 1 }
}
