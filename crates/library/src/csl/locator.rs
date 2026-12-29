//! Where in a source a citation points: "p. 12", "chap. 3".

use crate::js::{re, trim};

/// What a locator counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocatorLabel {
    Page,
    Chapter,
    Section,
    Volume,
    Figure,
    Note,
    Paragraph,
    Line,
}

impl LocatorLabel {
    fn read(written: &str) -> Option<LocatorLabel> {
        Some(match written {
            "p" | "pp" | "page" | "pages" => LocatorLabel::Page,
            "chap" | "chaps" | "chapter" | "chapters" => LocatorLabel::Chapter,
            "sec" | "secs" | "section" | "sections" => LocatorLabel::Section,
            "vol" | "vols" | "volume" | "volumes" => LocatorLabel::Volume,
            "fig" | "figs" | "figure" | "figures" => LocatorLabel::Figure,
            "n" | "nn" | "note" | "notes" => LocatorLabel::Note,
            "para" | "paras" | "paragraph" | "paragraphs" => LocatorLabel::Paragraph,
            "l" | "ll" | "line" | "lines" => LocatorLabel::Line,
            _ => return None,
        })
    }

    /// Its name in CSL.
    pub fn csl(self) -> &'static str {
        match self {
            LocatorLabel::Page => "page",
            LocatorLabel::Chapter => "chapter",
            LocatorLabel::Section => "section",
            LocatorLabel::Volume => "volume",
            LocatorLabel::Figure => "figure",
            LocatorLabel::Note => "note",
            LocatorLabel::Paragraph => "paragraph",
            LocatorLabel::Line => "line",
        }
    }
}

/// "p. 12" is page "12". A locator that says nothing of itself is a page; `None` when it is empty.
pub fn split_locator(raw: &str) -> Option<(LocatorLabel, String)> {
    let s = trim(raw);
    if s.is_empty() {
        return None;
    }
    let sign = re!(r"^([§¶])[§¶]*\s*(\S[\s\S]*)$").captures(s).map(|m| {
        let label = if &m[1] == "§" { LocatorLabel::Section } else { LocatorLabel::Paragraph };
        (label, m[2].to_string())
    });
    // The word must end where its label does, or "para. 5" would be page "ara. 5".
    let word = || {
        let m = re!(r"^([A-Za-z]+)(\.?)\s*([^\s.A-Za-z][\s\S]*|[\s\S]+)$").captures(s)?;
        let written = m[1].to_lowercase();
        let ended =
            !m[2].is_empty() || !m[3].starts_with(|c: char| c.is_alphabetic()) || s[m[1].len()..].starts_with(' ');
        // "n" and "l" alone are more often a page of their own than a label.
        let short = matches!(written.as_str(), "n" | "nn" | "l" | "ll") && m[2].is_empty();
        Some((LocatorLabel::read(&written).filter(|_| ended && !short)?, m[3].to_string()))
    };
    Some(sign.or_else(word).unwrap_or_else(|| (LocatorLabel::Page, s.to_string())))
}
