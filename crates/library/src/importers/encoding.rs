//! The bytes of a file as text. Bibliographies are often older than UTF-8.

use std::borrow::Cow;

use logic::lang::tr;

use super::record::{Diagnostic, fill};

/// What Windows-1252 has where Latin-1 has control characters, from 0x80. The five it leaves undefined
/// stay the control characters they are in Latin-1.
const WINDOWS: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// The text without its byte-order mark, and how many bytes were not UTF-8 and were read as Windows-1252.
/// Only those bytes are: a file put together from two encodings keeps both.
pub(crate) fn decode(bytes: &[u8]) -> (Cow<'_, str>, usize) {
    match bytes {
        [0xff, 0xfe, rest @ ..] => return (utf16(rest, u16::from_le_bytes), 0),
        [0xfe, 0xff, rest @ ..] => return (utf16(rest, u16::from_be_bytes), 0),
        _ => {}
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return (Cow::Borrowed(text), 0);
    }
    let (mut out, mut guessed) = (String::with_capacity(bytes.len()), 0);
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        for b in chunk.invalid() {
            out.push(if let 0x80..0xa0 = b { WINDOWS[usize::from(b - 0x80)] } else { char::from(*b) });
            guessed += 1;
        }
    }
    (Cow::Owned(out), guessed)
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Cow<'static, str> {
    let units = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]]));
    Cow::Owned(char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect())
}

/// Says that the encoding was guessed, when it was.
pub(crate) fn report_guess(guessed: usize, diagnostics: &mut Vec<Diagnostic>) {
    if guessed > 0 {
        let problem = tr(
            "not all UTF-8; bytes read as Windows-1252: {}. Check the accents",
            "n'est pas entièrement en UTF-8 ; octets lus en Windows-1252 : {}. Vérifiez les accents",
        );
        diagnostics.push(Diagnostic::new(tr("file", "fichier"), fill(problem, &[&guessed.to_string()])));
    }
}
