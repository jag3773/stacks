//! The library's doors to the real computer, shared by the app and the agent server. The library asks for a
//! vault, a network, a clock and a PDF reader through traits; here they are the disk through `store`, `ureq`
//! through `platform`, and PDFium. `Shelf` opens a vault and gives the library with all of them.
//!
//! Every call may wait for the disk, the network or the index: never on the UI thread. No runtime is needed,
//! `futures::executor::block_on` on any other thread will do.

mod clock;
mod http;
mod index;
mod links;
mod outside;
mod pdf;
mod reading;
mod series;
mod shelf;
mod tablet;
mod vault;

pub use crate::{
    clock::LocalClock,
    http::Web,
    index::{Automating, VaultIndex},
    links::IndexLinks,
    pdf::Pdfium,
    reading::Extracted,
    series::Series,
    shelf::{Shelf, plugin_installed},
    tablet::Computer,
    vault::IndexedVault,
};

use library::traits::LibraryError;
use store::StoreError;

/// What the disk refused, as the library says it.
fn refused(e: StoreError) -> LibraryError {
    match e {
        StoreError::NameTaken(p) => LibraryError::NameTaken(p),
        StoreError::NotFound(p) => LibraryError::NotFound(p),
        StoreError::ChangedOnDisk(p) => LibraryError::Changed(p),
        StoreError::Io(..) | StoreError::Denied(_) | StoreError::Index(_) => LibraryError::Io(e.to_string()),
        StoreError::NotText(_) | StoreError::NotAFile(_) | StoreError::Outside(_) | StoreError::BadPath(_) => {
            LibraryError::Invalid(e.to_string())
        }
    }
}
