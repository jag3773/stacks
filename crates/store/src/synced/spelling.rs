//! Whether a name is the one the disk has. A disk that ignores case finds `Note.md` as `note.md` too, which is another
//! path of the vault: nothing is there, and what is at the first is not to be replaced or trashed under the second.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use unicode_normalization::UnicodeNormalization;

use crate::{fs::same_file, stamp::Stamp};

/// Folders whose names are remembered: those on the way to the files being read.
const KEPT: usize = 8;

/// What a folder held when it looked like this.
struct Names {
    folder: PathBuf,
    look: Stamp,
    names: HashSet<String>,
}

/// On a disk that ignores case, every file asks for the names of its folder. At most `KEPT` folders, the last used last.
static KNOWN: Mutex<Vec<Names>> = Mutex::new(Vec::new());

/// What is at `at` is called `part`, in these letters and whatever its accent encoding.
pub(super) fn is_spelled(at: &Path, part: &str) -> bool {
    let low = part.to_lowercase();
    let other = if low == part { part.to_uppercase() } else { low };
    // Most disks of Linux tell letters apart, and answer here.
    if other == part || !same_file(at, &at.with_file_name(other)) {
        return true;
    }
    // A folder that does not tell its names leaves the file there: it is not for us to say it is gone.
    at.parent().is_none_or(|folder| holds_name(folder, part).unwrap_or(true))
}

fn holds_name(folder: &Path, name: &str) -> io::Result<bool> {
    let look = Stamp::of(&fs::metadata(folder)?);
    let mut known = KNOWN.lock().unwrap_or_else(|broken| broken.into_inner());
    if let Some(at) = known.iter().position(|k| k.folder == folder) {
        let kept = known.remove(at);
        if kept.look == look {
            let found = kept.names.contains(name);
            known.push(kept);
            return Ok(found);
        }
    }
    let mut names = HashSet::new();
    for entry in fs::read_dir(folder)? {
        names.extend(entry?.file_name().to_str().map(|name| name.nfc().collect::<String>()));
    }
    let found = names.contains(name);
    if known.len() == KEPT {
        known.remove(0);
    }
    known.push(Names { folder: folder.to_path_buf(), look, names });
    Ok(found)
}

#[cfg(test)]
mod tests {
    use platform::scratch::TempDir;

    use super::*;

    #[test]
    fn a_name_is_the_one_listed_even_just_after_it_changed() {
        let root = TempDir::new("spelling");
        fs::write(root.join("Cafe\u{301}.md"), "").unwrap();
        fs::write(root.join("note.md"), "").unwrap();
        let holds = |name: &str| holds_name(&root, name).unwrap();
        assert!(holds("Caf\u{e9}.md") && holds("note.md") && !holds("Note.md"));
        // The clock of some disks stands still for some milliseconds.
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::rename(root.join("note.md"), root.join("Note.md")).unwrap();
        assert!(holds("Note.md") && !holds("note.md"));
        for n in 0..2 * KEPT {
            let folder = root.join(n.to_string());
            fs::create_dir(&folder).unwrap();
            assert!(!holds_name(&folder, "x").unwrap());
        }
        assert!(KNOWN.lock().unwrap().len() <= KEPT);
        assert!(is_spelled(&root.join("Note.md"), "Note.md"));
    }

    /// Two files that are one, whose names differ by their letters: each has its own, as on a disk that ignores case only
    /// one of them has.
    #[cfg(target_os = "linux")]
    #[test]
    fn of_two_names_that_lead_to_one_file_only_those_listed_count() {
        let root = TempDir::new("spelling-links");
        fs::write(root.join("note.md"), "").unwrap();
        fs::hard_link(root.join("note.md"), root.join("NOTE.MD")).unwrap();
        fs::hard_link(root.join("note.md"), root.join("x")).unwrap();
        assert!(is_spelled(&root.join("note.md"), "note.md") && is_spelled(&root.join("NOTE.MD"), "NOTE.MD"));
        // What a disk that ignores case answers for a name it does not have.
        assert!(!is_spelled(&root.join("note.md"), "Note.md"));
    }
}
