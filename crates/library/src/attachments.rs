use crate::js::{re, trim};

pub const DEFAULT_FORMATS: [&str; 2] = ["pdf", "epub"];

pub fn parse_formats(text: &str) -> Vec<String> {
    parse_format_list(re!(r"[\s,;]+").split(text))
}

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

pub fn format_rank(extension: &str, formats: &[String]) -> usize {
    let extension = extension.to_lowercase();
    formats.iter().position(|f| *f == extension).unwrap_or(formats.len())
}

pub fn pick_main<'a, T>(files: &'a [T], extension: impl Fn(&T) -> String, formats: &[String]) -> Option<&'a T> {
    files.iter().min_by_key(|f| format_rank(&extension(f), formats))
}

pub fn extension_of(link_path: &str) -> String {
    let path = link_path.split('#').next().unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default();
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn by_preference(paths: &[String], formats: &[String]) -> Vec<String> {
    let mut out = paths.to_vec();
    out.sort_by_key(|p| format_rank(&extension_of(p), formats));
    out
}
