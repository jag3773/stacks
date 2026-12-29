//! A file of references that is elsewhere on the computer, such as in the downloads: read for an import, and never
//! written, moved or copied.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use library::{
    file_import,
    settings::ImportChoices,
    traits::LibraryError,
    zotero_import::{self, Preview},
};
use logic::lang::{colon, io_reason, tr};

use crate::Shelf;

/// Bytes of the largest file read: the export of a library of some hundred thousand works. A film chosen by mistake is
/// not taken in memory.
const MOST: u64 = 512 * 1024 * 1024;

impl Shelf {
    /// `zotero_import::plan` or `file_import::plan` for a file that is not in the vault. The notes it would write are
    /// the vault's, and so are the attachments it finds.
    pub fn plan_outside(&self, file: &Path, choices: &ImportChoices, zotero: bool) -> Result<Preview, LibraryError> {
        let name = file.file_name().unwrap_or(file.as_os_str()).to_string_lossy();
        let bytes = read(file, MOST).map_err(|e| {
            let what = format!("{name} {}", tr("could not be read", "n'a pas pu être lu"));
            LibraryError::Io(colon(what, io_reason(&e)))
        })?;
        let plan = if zotero { zotero_import::plan_outside } else { file_import::plan_outside };
        plan(&self.library, &name, &bytes, choices)
    }
}

fn read(file: &Path, most: u64) -> io::Result<Vec<u8>> {
    // Asked first: opening a pipe would wait for ever.
    let about = file.metadata()?;
    if about.is_dir() {
        return Err(io::ErrorKind::IsADirectory.into());
    }
    if !about.is_file() {
        return Err(io::Error::other(tr("this is not a file", "ce n'est pas un fichier")));
    }
    let mut bytes = Vec::new();
    // One more than is taken: it may have grown since.
    File::open(file)?.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(io::Error::other(tr("it is too large", "il est trop gros")));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_up_to_a_size_and_nothing_else_is() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let size = file.metadata().unwrap().len();
        assert_eq!(read(&file, size).unwrap().len() as u64, size);
        assert_eq!(read(&file, size - 1).unwrap_err().to_string(), "il est trop gros");
        assert_eq!(read(file.parent().unwrap(), size).unwrap_err().kind(), io::ErrorKind::IsADirectory);
    }
}
