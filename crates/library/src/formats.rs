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
pub use reading::{DocumentFormat, DocumentText, MAX_DOCUMENT_TEXT, document_format, read_pages};

use logic::lang::tr;

use crate::{
    identifiers::{Identifier, IdentifierKind, find_identifier_in_text, normalize_doi, normalize_isbn},
    js::{re, trim},
    traits::LibraryError,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InboxFormat {
    Pdf,
    Epub,
    Mobi,
    Docx,
    Odt,
}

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

pub fn inbox_format(extension: &str) -> Option<InboxFormat> {
    let extension = extension.to_lowercase();
    INBOX_EXTENSIONS.iter().find(|(known, _)| *known == extension).map(|(_, format)| *format)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo {
    pub identifiers: Vec<Identifier>,
    pub text: String,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub date: Option<String>,
    pub publisher: Option<String>,
    pub language: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub accessed: Option<String>,
    pub book: bool,
}

pub fn identifiers_of(info: &FileInfo) -> Vec<Identifier> {
    let mut out = info.identifiers.clone();
    out.extend(find_identifier_in_text(&info.text).filter(|found| !info.identifiers.contains(found)));
    out
}

pub fn file_complete(format: InboxFormat, bytes: &[u8]) -> bool {
    match format {
        InboxFormat::Pdf => false,
        InboxFormat::Mobi => mobi_complete(bytes),
        InboxFormat::Epub | InboxFormat::Docx | InboxFormat::Odt => zip_complete(bytes),
    }
}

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

const MAX_TEXT: usize = 200_000;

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

fn unique(found: impl Iterator<Item = Option<Identifier>>) -> Vec<Identifier> {
    let mut out: Vec<Identifier> = Vec::new();
    for id in found.flatten() {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}
