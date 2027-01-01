use std::io::{Cursor, Read};

use logic::lang::tr;
use zip::{
    ZipArchive,
    read::{ArchiveOffset, Config},
};

use super::refused;
use crate::traits::LibraryError;

pub const MAX_ENTRY_BYTES: usize = 32 * 1024 * 1024;

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

pub fn zip_complete(bytes: &[u8]) -> bool {
    let from = bytes.len().saturating_sub(22 + 65535);
    let Some(end) = (from..=bytes.len().saturating_sub(22)).rev().find(|at| bytes[*at..].starts_with(b"PK\x05\x06"))
    else {
        return false;
    };
    let (Some(size), Some(offset)) = (u32_at(bytes, end + 12), u32_at(bytes, end + 16)) else { return false };
    let (size, offset) = (size as usize, offset as usize);
    offset.checked_add(size).is_some_and(|after| after <= end) && bytes[offset..].starts_with(b"PK\x01\x02")
}

pub struct Archive<'a>(ZipArchive<Cursor<&'a [u8]>>);

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Archive<'a>, LibraryError> {
        let config = Config { archive_offset: ArchiveOffset::Known(0) };
        let zip = ZipArchive::with_config(config, Cursor::new(bytes));
        zip.map(Archive).map_err(|_| refused("the file is damaged or incomplete", "le fichier est abîmé ou incomplet"))
    }

    pub fn text(&mut self, name: &str) -> Result<Option<String>, LibraryError> {
        let any_case = || {
            let wanted = name.to_lowercase();
            self.0.file_names().position(|n| n.is_ok_and(|n| n.to_lowercase() == wanted))
        };
        let Some(index) = self.0.index_for_name(name).or_else(any_case) else { return Ok(None) };
        let damaged =
            |why: String| LibraryError::Invalid(format!("{name}: {} ({why})", tr("cannot be read", "illisible")));
        let entry = self.0.by_index(index).map_err(|e| damaged(e.to_string()))?;
        let mut out = Vec::new();
        entry.take(MAX_ENTRY_BYTES as u64 + 1).read_to_end(&mut out).map_err(|e| damaged(e.to_string()))?;
        if out.len() > MAX_ENTRY_BYTES {
            return Err(damaged(tr("too large", "trop grand").to_string()));
        }
        Ok(Some(utf8(&out)))
    }
}

pub fn utf8(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).into_owned()
}
