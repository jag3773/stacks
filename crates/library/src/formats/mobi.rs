//! Kindle books: MOBI, AZW, AZW3, and the old PRC. Laid out as the MobileRead wiki describes them.

use std::collections::HashMap;

use super::{FileInfo, archive::utf8, identifier_from, markup::one_line, refused, unique};
use crate::{js::trim, traits::LibraryError};

/// The bytes from `start` to `end`, as many as there are.
fn slice(b: &[u8], start: usize, end: usize) -> &[u8] {
    let end = end.min(b.len());
    &b[start.min(end)..end]
}

/// A number of up to four bytes, the highest first. A byte that is not there is a zero.
fn number(b: &[u8], at: usize, bytes: usize) -> usize {
    (0..bytes).fold(0, |n, i| n << 8 | at.checked_add(i).and_then(|at| b.get(at)).map_or(0, |v| usize::from(*v)))
}

/// Whether the book has arrived whole: its table of records is there, and the last one starts inside the
/// file.
pub fn mobi_complete(b: &[u8]) -> bool {
    let records = number(b, 76, 2);
    let table_end = 78 + records * 8;
    slice(b, 60, 68) == b"BOOKMOBI" && records > 0 && b.len() >= table_end && number(b, table_end - 8, 4) < b.len()
}

/// Reads the header of a book.
pub fn read_mobi(b: &[u8]) -> Result<FileInfo, LibraryError> {
    if !mobi_complete(b) {
        return Err(refused(
            "not a Kindle book, or not a whole one",
            "ce n'est pas un livre Kindle, ou il est incomplet",
        ));
    }
    // The first record, whose places are counted from its start.
    let head = slice(b, number(b, 78, 4), usize::MAX);
    if slice(head, 16, 20) != b"MOBI" {
        return Err(refused("not a Kindle book: no MOBI header", "ce n'est pas un livre Kindle : pas d'en-tête MOBI"));
    }
    let decode = if number(head, 28, 4) == 65001 { utf8 } else { windows_1252 };
    let text = |bytes: &[u8]| trim(&decode(bytes)).to_string();
    let name_at = number(head, 84, 4);
    let name = text(slice(head, name_at, name_at.saturating_add(number(head, 88, 4))));

    let has_metadata = number(head, 128, 4) & 0x40 != 0;
    let metadata = slice(head, number(head, 20, 4).saturating_add(16), usize::MAX);
    let mut fields = metadata_fields(if has_metadata { metadata } else { &[] }, text);
    // 100 is an author, once for each; 104 the ISBN; 503 the title, when it was changed.
    let mut all = |kind: usize| fields.remove(&kind).unwrap_or_default();
    let mut first = |kind: usize| all(kind).into_iter().find(|v| !v.is_empty());
    let info = FileInfo {
        title: first(503).or(Some(name).filter(|name| !name.is_empty())),
        date: first(106),
        publisher: first(101),
        language: first(524),
        description: first(103).and_then(|d| one_line(&d)),
        book: true,
        ..FileInfo::default()
    };
    let authors = all(100);
    let authors = authors.iter().flat_map(|a| a.split(';')).map(|a| trim(a).to_string());
    Ok(FileInfo {
        authors: authors.filter(|a| !a.is_empty()).collect(),
        identifiers: unique(all(104).iter().map(|v| identifier_from(v, "isbn"))),
        ..info
    })
}

/// The fields of the EXTH block, by their number. Reads up to the first that does not fit.
fn metadata_fields(block: &[u8], text: impl Fn(&[u8]) -> String) -> HashMap<usize, Vec<String>> {
    let mut out: HashMap<usize, Vec<String>> = HashMap::new();
    if !block.starts_with(b"EXTH") {
        return out;
    }
    let mut rest = slice(block, 12, usize::MAX);
    for _ in 0..number(block, 8, 4) {
        let length = number(rest, 4, 4);
        if length < 8 || length > rest.len() {
            break;
        }
        let (field, after) = rest.split_at(length);
        out.entry(number(field, 0, 4)).or_default().push(text(&field[8..]));
        rest = after;
    }
    out
}

/// Windows' Western European text, the encoding of the books that are not in UTF-8.
fn windows_1252(bytes: &[u8]) -> String {
    /// From 0x80 to 0x9f, where it is not Latin-1. The five that stand for nothing stay as they are.
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    let decode = |b: &u8| match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        b => char::from(*b),
    };
    bytes.iter().map(decode).collect()
}
