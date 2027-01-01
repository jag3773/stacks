//! The whole text of a file, to search in: books, Word, OpenDocument and PowerPoint files, workbooks. PDFs are read
//! by `crates/pdf`.

use std::{borrow::Cow, collections::HashMap};

use logic::documents::{Page, clean};

use super::{
    archive::Archive,
    epub,
    markup::{attribute, decode_xml, elements, markup_text},
    refused,
};
use crate::{js::re, traits::LibraryError};

/// The text kept of one file, in bytes: the longest books are under it, and a small archive can hold far more.
pub const MAX_DOCUMENT_TEXT: usize = 64 * 1024 * 1024;
/// A text without pages is cut in pieces of about this, so that a search reads a few of them.
const PIECE: usize = 8 * 1024;

/// The kinds of files searched, by what reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentFormat {
    Pdf,
    Epub,
    Docx,
    Odt,
    Pptx,
    Xlsx,
}

/// The format a file extension is searched as, if it is.
pub fn document_format(extension: &str) -> Option<DocumentFormat> {
    Some(match extension.to_lowercase().as_str() {
        "pdf" => DocumentFormat::Pdf,
        "epub" | "kepub" => DocumentFormat::Epub,
        "docx" => DocumentFormat::Docx,
        "odt" => DocumentFormat::Odt,
        "pptx" => DocumentFormat::Pptx,
        "xlsx" => DocumentFormat::Xlsx,
        _ => return None,
    })
}

/// The text of a file that is not a PDF. Slides and the sheets of a workbook have their number; the rest has no pages.
/// An error when it is not what its extension says.
pub fn read_pages(format: DocumentFormat, bytes: &[u8]) -> Result<Vec<Page>, LibraryError> {
    let mut archive = Archive::open(bytes)?;
    let mut out = Pages::default();
    match format {
        DocumentFormat::Pdf => return Err(refused("a PDF is read elsewhere", "un PDF se lit ailleurs")),
        DocumentFormat::Epub => {
            for page in epub::reading_order(&mut archive)? {
                // A page that is protected or damaged is left out.
                if let Ok(Some(html)) = archive.text(&page) {
                    out.pieces(&markup_text(&spelled_out(&html)));
                }
            }
        }
        DocumentFormat::Docx => {
            let body = archive.text("word/document.xml")?;
            let body = body.ok_or_else(|| refused("not a Word document", "ce n'est pas un document Word"))?;
            out.pieces(&office_text(&body));
            for notes in ["word/footnotes.xml", "word/endnotes.xml"] {
                out.pieces(&office_text(&archive.text(notes).ok().flatten().unwrap_or_default()));
            }
        }
        DocumentFormat::Odt => {
            let body = archive.text("content.xml")?;
            let body = body.ok_or_else(|| refused("not an OpenDocument text", "ce n'est pas un texte OpenDocument"))?;
            // A note is written in the middle of its sentence: it comes after the text. What was deleted while changes
            // are tracked is not in the text.
            let body = re!(r"<text:tracked-changes(?:\s[^>]*)?>[\s\S]*?</text:tracked-changes>").replace_all(&body, "");
            let note = re!(r"<text:note(?:\s[^>]*)?>[\s\S]*?</text:note>");
            out.pieces(&office_text(&note.replace_all(&body, "")));
            let notes: Vec<&str> = note.find_iter(&body).map(|note| note.as_str()).collect();
            out.pieces(&office_text(&notes.join("\n")));
        }
        DocumentFormat::Pptx => slides(&mut archive, &mut out)?,
        DocumentFormat::Xlsx => sheets(&mut archive, &mut out)?,
    }
    Ok(out.0)
}

#[derive(Default)]
struct Pages(Vec<Page>);

impl Pages {
    fn room(&self) -> usize {
        MAX_DOCUMENT_TEXT.saturating_sub(self.0.iter().map(|page| page.text.len()).sum())
    }

    /// A text without pages.
    fn pieces(&mut self, text: &str) {
        self.cut(None, text);
    }

    /// Cuts a text at the ends of its lines. A large sheet is several pieces of the same number.
    fn cut(&mut self, number: Option<usize>, text: &str) {
        let mut room = self.room();
        let mut piece = String::new();
        for line in clean(text).lines() {
            if line.len() >= room {
                break;
            }
            room -= line.len() + 1;
            piece.push_str(line);
            piece.push('\n');
            if piece.len() >= PIECE {
                self.0.push(Page { number, text: std::mem::take(&mut piece) });
            }
        }
        if !piece.trim().is_empty() {
            self.0.push(Page { number, text: piece });
        }
    }
}

/// A page of a book without its head, its letters and signs written by a name as they are: `&rsquo;`. Those of XML are
/// left to who takes the tags away.
fn spelled_out(html: &str) -> String {
    const LATIN: &str = "Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute \
        Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig \
        agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde \
        ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml";
    const SIGNS: &str = "rsquo’ lsquo‘ rdquo” ldquo“ sbquo‚ bdquo„ laquo« raquo» mdash— ndash– hellip… shy\u{ad} \
        oeligœ OEligŒ sect§ para¶ middot· bull• dagger† deg° copy© thinsp\u{2009} ensp\u{2002} emsp\u{2003}";
    let named = |found: &regex::Captures| {
        let latin = LATIN.split(' ').zip('À'..='ÿ').find(|(name, _)| *name == &found[1]).map(|(_, c)| c);
        let sign = || SIGNS.split(' ').find_map(|sign| sign.strip_prefix(&found[1])?.parse::<char>().ok());
        latin.or_else(sign).map_or_else(|| found[0].to_string(), String::from)
    };
    let body = re!(r"(?i)^[\s\S]*?</head\s*>").replace(html, "");
    // The blocks `markup_text` does not know: their words are not glued to the next.
    let body =
        re!(r"(?i)</(?:td|th|dt|dd|blockquote|figcaption|caption|section|article|pre)\s*>").replace_all(&body, "\n");
    re!("&([A-Za-z]{2,6});").replace_all(&body, named).into_owned()
}

/// The text of a part of an Office file: a line for each paragraph, a tab where one is, a hyphen that may cut a word.
fn office_text(xml: &str) -> String {
    let xml = re!(r"<(?:w:tab|text:tab|text:s)\b[^>]*/>").replace_all(xml, " ");
    let xml = re!(r"<(?:a:br|text:line-break)\b[^>]*/>|</a:p>").replace_all(&xml, "\n");
    // What was deleted while changes are tracked is not in the text, nor the code of a field.
    let xml = re!(r"<w:(?:delText|instrText)\b[^>]*>[\s\S]*?</w:(?:delText|instrText)>").replace_all(&xml, "");
    // Nor the place of a picture.
    let xml = re!(r"<wp(?:14)?:(?:posOffset|align|pct\w+)\b[^>]*>[^<]*</wp(?:14)?:\w+>").replace_all(&xml, "");
    let xml = re!(r"<w:noBreakHyphen\b[^>]*/>").replace_all(&xml, "\u{2011}");
    markup_text(&re!(r"<w:softHyphen\b[^>]*/>").replace_all(&xml, "\u{ad}"))
}

/// The files a part points to, by the name it gives each.
fn relations(archive: &mut Archive, part: &str) -> HashMap<String, String> {
    let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
    let xml = archive.text(&format!("{folder}/_rels/{name}.rels")).ok().flatten().unwrap_or_default();
    let relation = |attributes| {
        let target = attribute(attributes, "Target")?;
        // From the top of the archive when it starts with `/`.
        let place = if target.starts_with('/') { epub::resolve("", &target) } else { epub::resolve(folder, &target) };
        Some((attribute(attributes, "Id")?, place))
    };
    elements(&xml, "Relationship").iter().filter_map(|e| relation(e.attributes)).collect()
}

/// The parts `name` lists in `part`, in their order: the slides of a presentation, the sheets of a workbook.
fn listed(archive: &mut Archive, part: &str, name: &str) -> Result<Vec<String>, LibraryError> {
    let not_office = || refused("not an Office document", "ce n'est pas un document Office");
    let xml = archive.text(part)?.ok_or_else(not_office)?;
    let places = relations(archive, part);
    // `id` is the element's own number, `r:id` the name of the relation.
    let id = |attributes: &str| Some(re!(r#"\s[\w-]+:id\s*=\s*["']([^"']*)["']"#).captures(attributes)?[1].to_string());
    Ok(elements(&xml, name).iter().filter_map(|e| places.get(&id(e.attributes)?).cloned()).collect())
}

fn slides(archive: &mut Archive, out: &mut Pages) -> Result<(), LibraryError> {
    for (i, slide) in listed(archive, "ppt/presentation.xml", "sldId")?.iter().enumerate() {
        let mut text = office_text(&archive.text(slide).ok().flatten().unwrap_or_default());
        // What the speaker reads: one file at most.
        if let Some(notes) = relations(archive, slide).values().find(|place| place.contains("/notesSlides/")) {
            text.push('\n');
            text += &office_text(&archive.text(notes).ok().flatten().unwrap_or_default());
        }
        out.cut(Some(i + 1), &text);
    }
    Ok(())
}

/// Each row is a line. A cell holds its text, or the place of one in the list the sheets share.
fn sheets(archive: &mut Archive, out: &mut Pages) -> Result<(), LibraryError> {
    let sheets = listed(archive, "xl/workbook.xml", "sheet")?;
    let shared = archive.text("xl/sharedStrings.xml").ok().flatten().unwrap_or_default();
    let texts = |xml: &str| elements(xml, "t").iter().map(|t| decode_xml(t.content)).collect::<String>();
    let shared: Vec<String> = elements(&shared, "si").iter().map(|si| texts(si.content)).collect();
    for (i, sheet) in sheets.iter().enumerate() {
        let xml = archive.text(sheet).ok().flatten().unwrap_or_default();
        let (mut text, room) = (String::new(), out.room());
        for row in elements(&xml, "row") {
            for cell in elements(row.content, "c") {
                let value = || decode_xml(elements(cell.content, "v").first().map_or("", |v| v.content));
                let value = match attribute(cell.attributes, "t").as_deref() {
                    Some("s") => value().parse().ok().and_then(|n: usize| shared.get(n)).map_or("".into(), Cow::from),
                    Some("inlineStr") => Cow::from(texts(cell.content)),
                    _ => Cow::from(value()),
                };
                // A short list of texts can be told a million times.
                if text.len() + value.len() >= room {
                    out.cut(Some(i + 1), &text);
                    return Ok(());
                }
                if !value.is_empty() {
                    text.push_str(&value);
                    text.push(' ');
                }
            }
            text.push('\n');
        }
        out.cut(Some(i + 1), &text);
    }
    Ok(())
}
