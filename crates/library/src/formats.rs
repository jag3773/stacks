//! The file formats the inbox files beside notes, and what a file says about itself.
//!
//! This is the registry, and the shape every reader fills from the file's bytes, without the network:
//!
//! - EPUB, Kobo's included: the package's metadata, and the text of the first and last pages, where a
//!   copyright page names the ISBN when the metadata does not;
//! - Kindle: the header of the book. It is never encrypted, so protected books are known too;
//! - Word and OpenDocument: the document's properties, and its text.
//!
//! PDFs are read by `crates/pdf` (see `pdf`). Kindle's KFX is not read: its format is not documented.
//! These files may come from anywhere: one that is damaged, or made to harm, is an error.

mod archive;
mod epub;
mod markup;
mod mobi;
mod office;
mod reading;

pub use archive::{MAX_ENTRY_BYTES, zip_complete};
pub use epub::read_epub;
pub use markup::{decode_xml, markup_text};
pub use mobi::{mobi_complete, read_mobi};
pub use office::{read_docx, read_odt};
pub use reading::{DocumentFormat, MAX_DOCUMENT_TEXT, document_format, read_pages};

use logic::lang::tr;

use crate::{
    identifiers::{Identifier, IdentifierKind, find_identifier_in_text, normalize_doi, normalize_isbn},
    js::{re, trim},
    traits::LibraryError,
};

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

/// Whether a file has arrived whole: a copy, or a synchronization, may still be writing it. For a PDF,
/// ask `network::looks_complete`; here it is never whole.
pub fn file_complete(format: InboxFormat, bytes: &[u8]) -> bool {
    match format {
        InboxFormat::Pdf => false,
        InboxFormat::Mobi => mobi_complete(bytes),
        InboxFormat::Epub | InboxFormat::Docx | InboxFormat::Odt => zip_complete(bytes),
    }
}

/// Reads any file of the inbox but a PDF. An error when it is not what its extension says.
pub fn read_file(format: InboxFormat, bytes: &[u8]) -> Result<FileInfo, LibraryError> {
    match format {
        InboxFormat::Pdf => Err(refused("a PDF is read elsewhere", "un PDF se lit ailleurs")),
        InboxFormat::Epub => read_epub(bytes),
        InboxFormat::Mobi => read_mobi(bytes),
        InboxFormat::Docx => read_docx(bytes),
        InboxFormat::Odt => read_odt(bytes),
    }
}

fn refused(en: &'static str, fr: &'static str) -> LibraryError {
    LibraryError::Invalid(tr(en, fr).to_string())
}

/// How much text is kept to look for an identifier in, in characters.
const MAX_TEXT: usize = 200_000;

/// A value of the file's metadata as an ISBN or a DOI, when it is one. `scheme` is what the file says it is.
fn identifier_from(value: &str, scheme: &str) -> Option<Identifier> {
    let value = decode_xml(value);
    let value = trim(&value);
    let bare = re!(r"(?i)^(?:urn:)?isbn:?\s*").replace(value, "");
    if (re!("(?i)isbn").is_match(scheme)
        || re!("(?i)^(?:urn:)?isbn").is_match(value)
        || re!(r"(?i)^[\d\s-]{9,17}[\dX]$").is_match(&bare))
        && let Some(isbn) = normalize_isbn(&bare)
    {
        return Some(Identifier::new(IdentifierKind::Isbn, &isbn));
    }
    if re!("(?i)doi").is_match(scheme) || re!(r"(?i)^(?:urn:)?doi:|^10\.\d{4,}/|doi\.org/").is_match(value) {
        let doi = normalize_doi(&re!("(?i)^urn:doi:").replace(value, ""))?;
        return Some(Identifier::new(IdentifierKind::Doi, &doi));
    }
    None
}

/// Those that are there, each one once.
fn unique(found: impl Iterator<Item = Option<Identifier>>) -> Vec<Identifier> {
    let mut out: Vec<Identifier> = Vec::new();
    for id in found.flatten() {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}
