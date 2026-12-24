//! The file formats the inbox files beside notes, and what a file says about itself.
//!
//! This is the registry and the shape every reader fills. The readers themselves (EPUB, Kindle, Word and
//! OpenDocument) are not ported yet: each will be a function from the file's bytes to a `FileInfo`, and
//! PDFs are read by `crates/pdf`. Kindle's KFX is not read: its format is not documented.

use logic::lang::tr;

use crate::identifiers::{Identifier, find_identifier_in_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InboxFormat {
    Pdf,
    /// EPUB, including Kobo's `.kepub` and `.kepub.epub`.
    Epub,
    /// Kindle: MOBI, AZW, AZW3 and the old PRC.
    Mobi,
    Docx,
    Odt,
}

/// The file extensions the inbox files, and the format each is read as.
pub const INBOX_EXTENSIONS: &[(&str, InboxFormat)] = &[
    ("pdf", InboxFormat::Pdf),
    ("epub", InboxFormat::Epub),
    ("kepub", InboxFormat::Epub),
    ("mobi", InboxFormat::Mobi),
    ("azw", InboxFormat::Mobi),
    ("azw3", InboxFormat::Mobi),
    ("prc", InboxFormat::Mobi),
    ("docx", InboxFormat::Docx),
    ("odt", InboxFormat::Odt),
];

impl InboxFormat {
    /// How the format is named in messages, and as a source's origin.
    pub fn label(self) -> &'static str {
        match self {
            InboxFormat::Pdf => "PDF",
            InboxFormat::Epub => "EPUB",
            InboxFormat::Mobi => tr("Kindle book", "Livre Kindle"),
            InboxFormat::Docx => tr("Word document", "Document Word"),
            InboxFormat::Odt => tr("OpenDocument text", "Texte OpenDocument"),
        }
    }
}

/// The format the inbox reads a file extension as, if it does.
pub fn inbox_format(extension: &str) -> Option<InboxFormat> {
    let extension = extension.to_lowercase();
    INBOX_EXTENSIONS.iter().find(|(known, _)| *known == extension).map(|(_, format)| *format)
}

/// What a file says about itself, before any lookup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo {
    /// Identifiers of the file's own metadata, the most reliable first.
    pub identifiers: Vec<Identifier>,
    /// Text to search for a DOI, ISBN or PMID: opening pages, copyright page, body.
    pub text: String,
    pub title: Option<String>,
    pub authors: Vec<String>,
    /// Publication date, as it is written.
    pub date: Option<String>,
    pub publisher: Option<String>,
    pub language: Option<String>,
    pub description: Option<String>,
    /// The web page a browser printed this file from, and the day it did.
    pub url: Option<String>,
    pub accessed: Option<String>,
    /// An ebook: a source made from the file alone is a book.
    pub book: bool,
}

/// The identifiers to look a file up by: those of its metadata, then the first found in its text.
pub fn identifiers_of(info: &FileInfo) -> Vec<Identifier> {
    let mut out = info.identifiers.clone();
    out.extend(find_identifier_in_text(&info.text).filter(|found| !info.identifiers.contains(found)));
    out
}
