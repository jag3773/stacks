//! Finds PDFium, loads it once, and lets one thread at a time use it.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use pdfium_render::prelude::*;

use crate::PdfError;

/// PDFium is not thread-safe: whoever holds this lock is the only one to call it.
static ENGINE: Mutex<Engine> = Mutex::new(Engine { chosen: None, pdfium: None });

struct Engine {
    /// Where the app says the library is.
    chosen: Option<PathBuf>,
    /// Loaded at the first read, then kept until the program ends.
    pdfium: Option<Pdfium>,
}

fn engine() -> MutexGuard<'static, Engine> {
    // A panic in a read leaves PDFium as it was: at worst a document stays in memory.
    ENGINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Names the file to load PDFium from, before any other place. Says nothing if PDFium is loaded.
pub fn use_library(path: impl Into<PathBuf>) {
    engine().chosen = Some(path.into());
}

/// The library's file name on this system: `libpdfium.so`, `libpdfium.dylib`.
pub fn library_name() -> OsString {
    Pdfium::pdfium_platform_library_name()
}

/// Runs `read` with PDFium to itself, loading it first if need be.
pub fn with<T>(read: impl FnOnce(&dyn PdfiumLibraryBindings) -> Result<T, PdfError>) -> Result<T, PdfError> {
    let mut engine = engine();
    if engine.pdfium.is_none() {
        engine.pdfium = Some(load(&places(engine.chosen.as_deref()))?);
    }
    match &engine.pdfium {
        Some(pdfium) => read(pdfium.bindings()),
        None => Err(PdfError::NoLibrary(String::new())),
    }
}

/// Where the library may be, in order: the app's choice, beside the program, in a macOS bundle, in a
/// Linux installation, then `STACKS_PDFIUM`, for development.
fn places(chosen: Option<&Path>) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = chosen.map(Path::to_path_buf).into_iter().collect();
    let exe = std::env::current_exe().ok().and_then(|exe| exe.canonicalize().ok());
    if let Some(dir) = exe.as_deref().and_then(Path::parent) {
        places.extend(["", "../Frameworks", "../lib/stacks"].map(|sub| dir.join(sub).join(library_name())));
    }
    places.extend(std::env::var_os("STACKS_PDFIUM").filter(|path| !path.is_empty()).map(PathBuf::from));
    places
}

fn load(places: &[PathBuf]) -> Result<Pdfium, PdfError> {
    let mut tried = Vec::new();
    for path in places {
        if !path.is_file() {
            tried.push(format!("{} (no file)", path.display()));
            continue;
        }
        match Pdfium::bind_to_library(path) {
            Ok(bindings) => return Ok(Pdfium::new(bindings)),
            Err(why) => tried.push(format!("{} ({why:?})", path.display())),
        }
    }
    Err(PdfError::NoLibrary(tried.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_library_is_an_error_that_says_where_it_was_looked_for() {
        // The second file is there, and is no library.
        let places = [PathBuf::from("/nowhere/libpdfium.so"), std::env::current_exe().unwrap()];
        let Err(PdfError::NoLibrary(why)) = load(&places) else { panic!("loaded") };
        assert!(why.contains("/nowhere/libpdfium.so (no file)"), "{why}");
        assert!(why.contains(&places[1].display().to_string()), "{why}");
    }

    #[test]
    fn the_app_s_choice_comes_first_then_the_program_s_own_folder() {
        let places = places(Some(Path::new("/chosen/pdfium")));
        let beside = std::env::current_exe().unwrap().canonicalize().unwrap().with_file_name(library_name());
        assert_eq!(places[..2], [PathBuf::from("/chosen/pdfium"), beside]);
        assert!(places[2].ends_with(Path::new("../Frameworks").join(library_name())));
        assert!(places[3].ends_with(Path::new("../lib/stacks").join(library_name())));
    }
}
