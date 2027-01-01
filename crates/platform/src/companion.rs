//! Parabloom, the program that comes with the app: it expands the highlights of a PDF to whole paragraphs. It is a
//! program of its own, and not a crate, because the PDF library in it is under the AGPL (docs/exceptions.md).

use std::{
    env,
    path::{Path, PathBuf},
};

/// Where it may be, in order: in a macOS bundle, in a Linux installation, then `STACKS_PARABLOOM`, for development. Not
/// beside the app, which may be in `/usr/local/bin`, where the user could have put another.
fn places(exe: Option<&Path>, named: Option<PathBuf>) -> Vec<PathBuf> {
    let file = format!("parabloom{}", env::consts::EXE_SUFFIX);
    let mut places = Vec::new();
    if let Some(dir) = exe.and_then(Path::parent) {
        places.extend(["../Helpers", "../lib/stacks"].map(|sub| dir.join(sub).join(&file)));
    }
    places.extend(named);
    // The tests use the one `cargo xtask parabloom` put in the target folder.
    #[cfg(any(test, feature = "testing"))]
    places.extend(exe.into_iter().flat_map(Path::ancestors).map(|dir| dir.join("parabloom").join(&file)));
    places
}

/// The Parabloom that came with the app. None is looked for elsewhere: its version is the one the app was tried with.
pub fn parabloom() -> Option<PathBuf> {
    let exe = env::current_exe().ok().and_then(|exe| exe.canonicalize().ok());
    let named = env::var_os("STACKS_PARABLOOM").filter(|path| !path.is_empty()).map(PathBuf::from);
    places(exe.as_deref(), named).into_iter().find(|file| file.is_absolute() && file.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_looked_for_where_each_package_puts_it() {
        let all = places(Some(Path::new("/app/MacOS/stacks")), Some("/named/parabloom".into()));
        let file = format!("parabloom{}", env::consts::EXE_SUFFIX);
        let packaged = ["/app/MacOS/../Helpers", "/app/MacOS/../lib/stacks"];
        assert_eq!(all[..2], packaged.map(|dir| Path::new(dir).join(&file)));
        assert_eq!(all[2], Path::new("/named/parabloom"));
        assert_eq!(places(None, None), [] as [PathBuf; 0]);
    }
}
