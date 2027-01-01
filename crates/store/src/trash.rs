//! The vault's trash: the hidden folder `.trash`, which the index ignores. Nothing is destroyed. A small file beside
//! what is in it says where each item was: a name taken in the
//! trash is numbered there, and the item comes back under its own.

use std::{
    collections::HashMap,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::vault::{move_as, write};

const TRASH: &str = ".trash";

/// In the trash: one `name<tab>path` line per item, the path it had, from the top of the vault and written with `/`. Lines
/// are added as items come in; of two for one name, the last counts.
const ORIGINS: &str = ".origins";

/// Moves the note or folder to the vault's trash, and keeps where it was.
pub fn trash(root: &Path, path: &Path) -> io::Result<PathBuf> {
    trash_as(root, path, path)
}

/// The same for `item`, which is what was at `path`, or a copy of it.
pub(crate) fn trash_as(root: &Path, item: &Path, path: &Path) -> io::Result<PathBuf> {
    let gone = move_as(item, &bin(root)?, path.file_name().unwrap_or_default())?;
    // The item is safe in the trash: without its line, it only comes back at the top of the vault.
    keep_origin(root, path, &gone).ok();
    Ok(gone)
}

/// The folder of the trash, made if there is none.
pub(crate) fn bin(root: &Path) -> io::Result<PathBuf> {
    let bin = root.join(TRASH);
    fs::create_dir_all(&bin)?;
    Ok(bin)
}

fn keep_origin(root: &Path, path: &Path, gone: &Path) -> io::Result<()> {
    let was = path.strip_prefix(root).ok().and_then(Path::to_str);
    let Some((was, name)) = was.zip(gone.file_name().and_then(|name| name.to_str())) else { return Ok(()) };
    let line = format!("{name}\t{}\n", was.replace(std::path::MAIN_SEPARATOR, "/"));
    if line.matches(['\t', '\n', '\r']).count() > 2 {
        return Ok(());
    }
    let mut file = fs::OpenOptions::new().append(true).create(true).open(root.join(TRASH).join(ORIGINS))?;
    file.write_all(line.as_bytes())
}

/// The path each item of the trash had in the vault, by its name there. A line that would lead out of the vault or into a
/// hidden folder is left out: the file may have been changed by hand.
pub fn origins(root: &Path) -> HashMap<String, String> {
    let text = fs::read_to_string(root.join(TRASH).join(ORIGINS)).unwrap_or_default();
    let lines = text.lines().filter_map(|line| line.split_once('\t'));
    let plain = |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', ':']);
    lines.filter(|(_, was)| was.split('/').all(plain)).map(|(name, was)| (name.to_string(), was.to_string())).collect()
}

/// Contents of the vault's trash, most recently modified first.
pub fn trashed(root: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(root.join(TRASH)).into_iter().flatten().flatten().filter(|e| e.file_name() != ORIGINS);
    let mut found: Vec<(SystemTime, PathBuf)> =
        entries.map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH), e.path())).collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

/// Takes `path` out of the trash and puts it back in the folder it came from, made again if it is gone; at the top of
/// the vault if that is not known or cannot be. It has its name again, numbered if taken: nothing is overwritten.
pub fn restore(root: &Path, path: &Path) -> io::Result<PathBuf> {
    let mut origins = origins(root);
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    // What is taken from inside a folder of the trash has no line of its own.
    let known = origins.get(&name).filter(|_| path.parent() == Some(&root.join(TRASH)));
    let was = known.map(|was| root.join(was));
    let own = was.as_deref().unwrap_or(path).file_name().unwrap_or_default();
    let folder = was.as_deref().and_then(Path::parent).filter(|dir| fs::create_dir_all(dir).is_ok());
    let back = move_as(path, folder.unwrap_or(root), own)?;
    if origins.remove(&name).is_some() {
        origins.retain(|name, _| root.join(TRASH).join(name).symlink_metadata().is_ok());
        let mut lines: Vec<String> = origins.iter().map(|(name, was)| format!("{name}\t{was}\n")).collect();
        lines.sort();
        write(&root.join(TRASH).join(ORIGINS), lines.concat()).ok();
    }
    Ok(back)
}

#[cfg(test)]
mod tests {
    use platform::scratch::TempDir;

    use super::*;
    use crate::vault::stem;

    #[test]
    fn restores_from_the_trash() {
        let root = TempDir::new("restore");
        fs::create_dir_all(root.join("Dossier")).unwrap();
        assert!(trashed(&root).is_empty());
        for (name, text) in [("A.md", "premier"), ("Dossier/b.md", "dedans")] {
            fs::write(root.join(name), text).unwrap();
        }
        trash(&root, &root.join("A.md")).unwrap();
        trash(&root, &root.join("Dossier")).unwrap();
        // The name was taken in the meantime: the restored note gets another, nothing is overwritten.
        fs::write(root.join("A.md"), "second").unwrap();
        let mut names: Vec<String> = trashed(&root).iter().map(|p| stem(p)).collect();
        names.sort();
        assert_eq!(names, ["A", "Dossier"]);
        assert_eq!(restore(&root, &root.join(".trash/A.md")).unwrap(), root.join("A 2.md"));
        assert_eq!(restore(&root, &root.join(".trash/Dossier")).unwrap(), root.join("Dossier"));
        assert_eq!(fs::read_to_string(root.join("A.md")).unwrap(), "second");
        assert_eq!(fs::read_to_string(root.join("A 2.md")).unwrap(), "premier");
        assert_eq!(fs::read_to_string(root.join("Dossier/b.md")).unwrap(), "dedans");
        assert!(trashed(&root).is_empty());
    }

    #[test]
    fn an_item_goes_back_to_its_folder() {
        let root = TempDir::new("restore-folder");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::create_dir_all(root.join("c")).unwrap();
        fs::write(root.join("a/b/Note.md"), "one").unwrap();
        fs::write(root.join("c/Note.md"), "two").unwrap();
        let one = trash(&root, &root.join("a/b/Note.md")).unwrap();
        let two = trash(&root, &root.join("c/Note.md")).unwrap();
        // Two with one name are told apart, and a folder that is gone is made again.
        fs::remove_dir_all(root.join("a")).unwrap();
        assert_eq!(restore(&root, &two).unwrap(), root.join("c/Note.md"));
        assert_eq!(restore(&root, &one).unwrap(), root.join("a/b/Note.md"));
        assert_eq!(fs::read_to_string(root.join("a/b/Note.md")).unwrap(), "one");
        assert!(origins(&root).is_empty() && trashed(&root).is_empty());
        // A file is where the folder was: the top of the vault takes the note.
        let one = trash(&root, &root.join("a/b/Note.md")).unwrap();
        fs::remove_dir_all(root.join("a")).unwrap();
        fs::write(root.join("a"), "").unwrap();
        assert_eq!(restore(&root, &one).unwrap(), root.join("Note.md"));
    }

    #[test]
    fn a_line_changed_by_hand_leads_nowhere_else() {
        let root = TempDir::new("restore-hand");
        fs::create_dir_all(root.join(".trash")).unwrap();
        fs::write(
            root.join(".trash/.origins"),
            "a.md\t../a.md\nb.md\t.obsidian/b.md\nc.md\t/etc/c.md\nd\nd.md\td/e/d.md\n",
        )
        .unwrap();
        for name in ["a.md", "b.md", "c.md", "d.md"] {
            fs::write(root.join(".trash").join(name), "").unwrap();
        }
        assert_eq!(restore(&root, &root.join(".trash/a.md")).unwrap(), root.join("a.md"));
        assert_eq!(restore(&root, &root.join(".trash/b.md")).unwrap(), root.join("b.md"));
        assert_eq!(restore(&root, &root.join(".trash/c.md")).unwrap(), root.join("c.md"));
        assert_eq!(restore(&root, &root.join(".trash/d.md")).unwrap(), root.join("d/e/d.md"));
        assert!(!root.join(".obsidian").exists());
    }
}
