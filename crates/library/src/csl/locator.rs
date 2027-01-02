use crate::js::{re, trim};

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

pub fn split_locator(raw: &str) -> Option<(LocatorLabel, String)> {
    let s = trim(raw);
    if s.is_empty() {
        return None;
    }
    let sign = re!(r"^([§¶])[§¶]*\s*(\S[\s\S]*)$").captures(s).map(|m| {
        let label = if &m[1] == "§" { LocatorLabel::Section } else { LocatorLabel::Paragraph };
        (label, m[2].to_string())
    });
    let word = || {
        let m = re!(r"^([A-Za-z]+)(\.?)\s*([^\s.A-Za-z][\s\S]*|[\s\S]+)$").captures(s)?;
        let written = m[1].to_lowercase();
        let ended =
            !m[2].is_empty() || !m[3].starts_with(|c: char| c.is_alphabetic()) || s[m[1].len()..].starts_with(' ');
        let short = matches!(written.as_str(), "n" | "nn" | "l" | "ll") && m[2].is_empty();
        Some((LocatorLabel::read(&written).filter(|_| ended && !short)?, m[3].to_string()))
    };
    Some(sign.or_else(word).unwrap_or_else(|| (LocatorLabel::Page, s.to_string())))
}
