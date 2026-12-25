//! Which of a source's attachments is its main file.
//!
//! A source keeps every file in one list. Its main file is the attachment in the most preferred format
//! (the setting `preferredFormats`, "pdf, epub" by default); among files of one format, the first
//! listed. A file in no preferred format is the main file only when nothing else is attached. Names play
//! no part, so renaming a file or changing a citekey never changes which file is the main one.

use crate::js::{re, trim};

pub const DEFAULT_FORMATS: [&str; 2] = ["pdf", "epub"];

/// The formats of a setting typed by hand: "pdf, .EPUB docx" is pdf, epub and docx.
pub fn parse_formats(text: &str) -> Vec<String> {
    parse_format_list(re!(r"[\s,;]+").split(text))
}

/// Formats in lower case, without dots or repeats.
pub fn parse_format_list<S: AsRef<str>>(parts: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut out = Vec::new();
    for part in parts {
        let format = trim(part.as_ref()).trim_start_matches('.').to_lowercase();
        if !format.is_empty() && !out.contains(&format) {
            out.push(format);
        }
    }
    out
}

/// The place of an extension in the preferred formats; their number when it is not one of them.
pub fn format_rank(extension: &str, formats: &[String]) -> usize {
    let extension = extension.to_lowercase();
    formats.iter().position(|f| *f == extension).unwrap_or(formats.len())
}

/// The main file among a source's attachments, in the order of their list.
pub fn pick_main<'a, T>(files: &'a [T], extension: impl Fn(&T) -> String, formats: &[String]) -> Option<&'a T> {
    // `min_by_key` keeps the first of several equals.
    files.iter().min_by_key(|f| format_rank(&extension(f), formats))
}

/// The extension of a link's path or of a file name, in lower case: "pdf" for "a/b.PDF#page=2". Empty
/// when there is none.
pub fn extension_of(link_path: &str) -> String {
    let path = link_path.split('#').next().unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default();
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// The paths with the preferred formats first, in the order given otherwise.
pub fn by_preference(paths: &[String], formats: &[String]) -> Vec<String> {
    let mut out = paths.to_vec();
    out.sort_by_key(|p| format_rank(&extension_of(p), formats));
    out
}
