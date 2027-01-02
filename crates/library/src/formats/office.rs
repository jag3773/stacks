use super::{
    FileInfo, MAX_TEXT,
    archive::Archive,
    identifier_from,
    markup::{elements, first_text, markup_text},
    refused, unique,
};
use crate::{
    js::{re, trim},
    traits::LibraryError,
};

fn creators(field: Option<String>) -> Vec<String> {
    let field = field.unwrap_or_default();
    let names = re!(r"\s*(?:;|\band\b|&)\s*").split(&field).map(trim).filter(|name| !name.is_empty());
    names.map(str::to_string).collect()
}

fn document(properties: &str, body: &str, creator: Option<String>) -> FileInfo {
    let text = markup_text(body);
    let end = text.char_indices().nth(MAX_TEXT).map_or(text.len(), |(at, _)| at);
    FileInfo {
        text: text[..end].to_string(),
        title: first_text(properties, "title"),
        authors: creators(creator),
        language: first_text(properties, "language"),
        description: first_text(properties, "description"),
        ..FileInfo::default()
    }
}

pub fn read_docx(bytes: &[u8]) -> Result<FileInfo, LibraryError> {
    let mut archive = Archive::open(bytes)?;
    let not_word = || refused("not a Word document", "ce n'est pas un document Word");
    let body = archive.text("word/document.xml")?.ok_or_else(not_word)?;
    let core = archive.text("docProps/core.xml")?.unwrap_or_default();
    let ids = elements(&core, "identifier");
    Ok(FileInfo {
        identifiers: unique(ids.iter().map(|e| identifier_from(&markup_text(e.content), ""))),
        ..document(&core, &body, first_text(&core, "creator"))
    })
}

pub fn read_odt(bytes: &[u8]) -> Result<FileInfo, LibraryError> {
    let mut archive = Archive::open(bytes)?;
    let not_odt = || refused("not an OpenDocument text", "ce n'est pas un texte OpenDocument");
    let body = archive.text("content.xml")?.ok_or_else(not_odt)?;
    let meta = archive.text("meta.xml")?.unwrap_or_default();
    let creator = first_text(&meta, "initial-creator").or_else(|| first_text(&meta, "creator"));
    Ok(document(&meta, &body, creator))
}
