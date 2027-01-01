//! Where a path really leads, even while the disk it is on is not there.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// More links in a row than this turn in a circle.
const LINKS: usize = 32;

/// The same for every way to a folder, before it is there and after: links are followed as far as the disk tells, those
/// that lead to an unplugged disk too.
pub fn real(path: &Path) -> PathBuf {
    let mut at = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    for _ in 0..LINKS {
        match follow(&at) {
            Ok(real) => return real,
            Err(Some(next)) => at = next,
            Err(None) => break,
        }
    }
    at
}

/// The real place, or where the first link that leads nowhere says to go on.
fn follow(path: &Path) -> Result<PathBuf, Option<PathBuf>> {
    for at in path.ancestors() {
        let Ok(rest) = path.strip_prefix(at) else { break };
        // A folder joined with nothing would end with a separator.
        let with = |found: PathBuf| if rest.as_os_str().is_empty() { found } else { found.join(rest) };
        if let Ok(found) = fs::canonicalize(at) {
            return Ok(with(found));
        }
        if let Ok(target) = fs::read_link(at) {
            return Err(Some(with(at.parent().unwrap_or(at).join(target))));
        }
    }
    Err(None)
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::scratch::TempDir;

    #[test]
    fn a_folder_has_one_place_while_its_disk_is_away() {
        let dir = TempDir::new("real");
        let root = fs::canonicalize(&*dir).unwrap();
        fs::create_dir_all(root.join("disk/notes/deep")).unwrap();
        symlink(root.join("disk"), root.join("short")).unwrap();
        symlink("short/notes", root.join("Notes")).unwrap();
        let ways = ["disk/notes/deep", "short/notes/deep", "Notes/deep"];
        let all = || ways.map(|way| real(&root.join(way)));
        let there = all();
        assert_eq!(there, [(); 3].map(|()| root.join("disk/notes/deep")));
        fs::rename(root.join("disk"), root.join("away")).unwrap();
        assert_eq!(all(), there);
        assert_eq!(real(&root.join("Notes")), root.join("disk/notes"));
        symlink("circle", root.join("circle")).unwrap();
        assert!(real(&root.join("circle/a")).ends_with("a"), "it ends");
    }
}
