//! Reading a file whole, with the state it was in: what a later write compares to know that nobody else
//! wrote it.

use std::{
    fs,
    io::{self, Read},
    path::Path,
};

use crate::walk::nanoseconds;

/// The state of a file when it was read or written: another state means somebody wrote it since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stamp {
    pub size: u64,
    pub mtime_ns: i64,
    /// The file itself: another program that replaces it atomically makes a new one. 0 where the system
    /// does not say.
    pub inode: u64,
}

impl Stamp {
    pub(crate) fn of(meta: &fs::Metadata) -> Stamp {
        #[cfg(unix)]
        let inode = std::os::unix::fs::MetadataExt::ino(meta);
        #[cfg(not(unix))]
        let inode = 0;
        Stamp { size: meta.len(), mtime_ns: meta.modified().map_or(0, nanoseconds), inode }
    }
}

/// The content of the plain file at `path`, and its state before it was read. `InvalidInput` for a folder,
/// a pipe or a device: opening a pipe would wait for ever.
pub(crate) fn read_file(path: &Path) -> io::Result<(Vec<u8>, Stamp)> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut file = fs::File::open(path)?;
    let stamp = Stamp::of(&file.metadata()?);
    let mut bytes = Vec::with_capacity(stamp.size.min(1 << 26) as usize);
    file.read_to_end(&mut bytes)?;
    Ok((bytes, stamp))
}

/// The bytes as text; `None` if they are not UTF-8, or start like a binary file.
pub(crate) fn text_of(bytes: Vec<u8>) -> Option<String> {
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}
