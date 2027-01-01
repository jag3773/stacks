use std::{borrow::Cow, collections::HashMap};

use logic::documents::{Page, clean};

use super::{
    archive::Archive,
    epub,
    markup::{attribute, decode_xml, elements, markup_text},
    refused,
};
use crate::{js::re, traits::LibraryError};

pub const MAX_DOCUMENT_TEXT: usize = 64 * 1024 * 1024;
const PIECE: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentFormat {
    Pdf,
    Epub,
    Docx,
    Odt,
    Pptx,
    Xlsx,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentText {
    pub pages: Vec<Page>,
    pub whole: bool,
}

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

pub fn read_pages(format: DocumentFormat, bytes: &[u8]) -> Result<DocumentText, LibraryError> {
    let mut archive = Archive::open(bytes)?;
    let mut out = Pages::default();
    match format {
        DocumentFormat::Pdf => return Err(refused("a PDF is read elsewhere", "un PDF se lit ailleurs")),
        DocumentFormat::Epub => {
            for page in epub::reading_order(&mut archive)? {
                let html = out.required(page.map_or(Ok(None), |page| archive.text(&page)));
                out.pieces(&markup_text(&spelled_out(&html)));
            }
        }
        DocumentFormat::Docx => {
            let body = archive.text("word/document.xml")?;
            let body = body.ok_or_else(|| refused("not a Word document", "ce n'est pas un document Word"))?;
            out.pieces(&office_text(&body));
            for notes in ["word/footnotes.xml", "word/endnotes.xml"] {
                let notes = out.optional(archive.text(notes));
                out.pieces(&office_text(&notes));
            }
        }
        DocumentFormat::Odt => {
            let body = archive.text("content.xml")?;
            let body = body.ok_or_else(|| refused("not an OpenDocument text", "ce n'est pas un texte OpenDocument"))?;
            let body = re!(r"<text:tracked-changes(?:\s[^>]*)?>[\s\S]*?</text:tracked-changes>").replace_all(&body, "");
            let note = re!(r"<text:note(?:\s[^>]*)?>[\s\S]*?</text:note>");
            out.pieces(&office_text(&note.replace_all(&body, "")));
            let notes: Vec<&str> = note.find_iter(&body).map(|note| note.as_str()).collect();
            out.pieces(&office_text(&notes.join("\n")));
        }
        DocumentFormat::Pptx => slides(&mut archive, &mut out)?,
        DocumentFormat::Xlsx => sheets(&mut archive, &mut out)?,
    }
    if out.missed && out.pages.iter().all(|page| page.text.trim().is_empty()) {
        return Err(refused("nothing in the file can be read", "rien dans le fichier n'est lisible"));
    }
    Ok(DocumentText { pages: out.pages, whole: !out.missed })
}

#[derive(Default)]
struct Pages {
    pages: Vec<Page>,
    missed: bool,
}

impl Pages {
    fn room(&self) -> usize {
        MAX_DOCUMENT_TEXT.saturating_sub(self.pages.iter().map(|page| page.text.len()).sum())
    }

    fn optional(&mut self, part: Result<Option<String>, LibraryError>) -> String {
        self.missed |= part.is_err();
        part.ok().flatten().unwrap_or_default()
    }

    fn required(&mut self, part: Result<Option<String>, LibraryError>) -> String {
        self.missed |= matches!(part, Ok(None));
        self.optional(part)
    }

    fn pieces(&mut self, text: &str) {
        self.cut(None, text);
    }

    fn cut(&mut self, number: Option<usize>, text: &str) {
        let mut room = self.room();
        let mut piece = String::new();
        for line in clean(text).lines() {
            if line.len() >= room {
                self.missed = true;
                break;
            }
            room -= line.len() + 1;
            piece.push_str(line);
            piece.push('\n');
            if piece.len() >= PIECE {
                self.pages.push(Page { number, text: std::mem::take(&mut piece) });
            }
        }
        if !piece.trim().is_empty() {
            self.pages.push(Page { number, text: piece });
        }
    }
}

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
    let body =
        re!(r"(?i)</(?:td|th|dt|dd|blockquote|figcaption|caption|section|article|pre)\s*>").replace_all(&body, "\n");
    re!("&([A-Za-z]{2,6});").replace_all(&body, named).into_owned()
}

fn office_text(xml: &str) -> String {
    let xml = re!(r"<(?:w:tab|text:tab|text:s)\b[^>]*/>").replace_all(xml, " ");
    let xml = re!(r"<(?:a:br|text:line-break)\b[^>]*/>|</a:p>").replace_all(&xml, "\n");
    let xml = re!(r"<w:(?:delText|instrText)\b[^>]*>[\s\S]*?</w:(?:delText|instrText)>").replace_all(&xml, "");
    let xml = re!(r"<wp(?:14)?:(?:posOffset|align|pct\w+)\b[^>]*>[^<]*</wp(?:14)?:\w+>").replace_all(&xml, "");
    let xml = re!(r"<w:noBreakHyphen\b[^>]*/>").replace_all(&xml, "\u{2011}");
    markup_text(&re!(r"<w:softHyphen\b[^>]*/>").replace_all(&xml, "\u{ad}"))
}

fn relations(xml: &str, part: &str) -> HashMap<String, String> {
    let folder = part.rsplit_once('/').map_or("", |(folder, _)| folder);
    let relation = |attributes| {
        let target = attribute(attributes, "Target")?;
        let place = if target.starts_with('/') { epub::resolve("", &target) } else { epub::resolve(folder, &target) };
        Some((attribute(attributes, "Id")?, place))
    };
    elements(xml, "Relationship").iter().filter_map(|e| relation(e.attributes)).collect()
}

fn relations_part(part: &str) -> String {
    let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
    format!("{folder}/_rels/{name}.rels")
}

fn listed(archive: &mut Archive, part: &str, name: &str) -> Result<Vec<Option<String>>, LibraryError> {
    let not_office = || refused("not an Office document", "ce n'est pas un document Office");
    let xml = archive.text(part)?.ok_or_else(not_office)?;
    let places = relations(&archive.text(&relations_part(part))?.unwrap_or_default(), part);
    let id = |attributes: &str| Some(re!(r#"\s[\w-]+:id\s*=\s*["']([^"']*)["']"#).captures(attributes)?[1].to_string());
    Ok(elements(&xml, name).iter().filter_map(|e| Some(places.get(&id(e.attributes)?).cloned())).collect())
}

fn slides(archive: &mut Archive, out: &mut Pages) -> Result<(), LibraryError> {
    for (i, slide) in listed(archive, "ppt/presentation.xml", "sldId")?.iter().enumerate() {
        let Some(slide) = slide else {
            out.missed = true;
            continue;
        };
        let mut text = office_text(&out.required(archive.text(slide)));
        let beside = out.optional(archive.text(&relations_part(slide)));
        if let Some(notes) = relations(&beside, slide).values().find(|place| place.contains("/notesSlides/")) {
            text.push('\n');
            text += &office_text(&out.required(archive.text(notes)));
        }
        out.cut(Some(i + 1), &text);
    }
    Ok(())
}

fn sheets(archive: &mut Archive, out: &mut Pages) -> Result<(), LibraryError> {
    let sheets = listed(archive, "xl/workbook.xml", "sheet")?;
    let shared = archive.text("xl/sharedStrings.xml").ok().flatten().unwrap_or_default();
    let texts = |xml: &str| elements(xml, "t").iter().map(|t| decode_xml(t.content)).collect::<String>();
    let shared: Vec<String> = elements(&shared, "si").iter().map(|si| texts(si.content)).collect();
    for (i, sheet) in sheets.iter().enumerate() {
        let Some(sheet) = sheet else {
            out.missed = true;
            continue;
        };
        let xml = out.required(archive.text(sheet));
        let (mut text, room) = (String::new(), out.room());
        for row in elements(&xml, "row") {
            for cell in elements(row.content, "c") {
                let value = || decode_xml(elements(cell.content, "v").first().map_or("", |v| v.content));
                let value = match attribute(cell.attributes, "t").as_deref() {
                    Some("s") => {
                        let place = value();
                        let text = place.trim().parse().ok().and_then(|n: usize| shared.get(n));
                        out.missed |= text.is_none() && !place.trim().is_empty();
                        text.map_or("".into(), Cow::from)
                    }
                    Some("inlineStr") => Cow::from(texts(cell.content)),
                    _ => Cow::from(value()),
                };
                if text.len() + value.len() >= room {
                    out.missed = true;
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
