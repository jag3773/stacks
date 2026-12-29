//! The `file` field, which each program writes in its own way.

use crate::js::{re, trim};

/// Splits at the separators that no `\` escapes. The escapes stay, or are removed.
fn split_unescaped(s: &str, separator: char, unescape: bool) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == separator {
            out.push(String::new());
            continue;
        }
        let Some(piece) = out.last_mut() else { break };
        match chars.as_str().chars().next() {
            Some(escaped) if c == '\\' => {
                chars.next();
                if !unescape {
                    piece.push(c);
                }
                piece.push(escaped);
            }
            _ => piece.push(c),
        }
    }
    out
}

/// The paths of a `file` field: JabRef's "description:path:type;…", the ":path:pdf" of Zotero and
/// Mendeley, or paths alone.
pub fn bib_files(field: &str) -> Vec<String> {
    // Only JabRef escapes its separators. Elsewhere a `\` is part of a Windows path.
    let escaped = re!(r"\\[:;]").is_match(field);
    let split = |s: &str, separator: char, unescape: bool| {
        if escaped { split_unescaped(s, separator, unescape) } else { s.split(separator).map(String::from).collect() }
    };
    let path = |file: &String| {
        let parts = split(file, ':', true);
        // "desc:C:\path\file.pdf:PDF" has the letter of the drive as a part of its own.
        let path = if parts.len() < 3 { parts.join(":") } else { parts[1..parts.len() - 1].join(":") };
        trim(&path).to_string()
    };
    split(field, ';', false).iter().map(path).filter(|path| !path.is_empty()).collect()
}
