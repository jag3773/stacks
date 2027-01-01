use std::process::Command;

use platform::scratch::TempDir;
use sync::crypto::seal::sha256;

use super::*;

fn sum(text: &str) -> Hash {
    sha256(text.as_bytes())
}

fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

fn folder(name: &str, files: &[(&str, &str)]) -> (TempDir, VaultFolder) {
    let root = TempDir::new(name);
    for (file, text) in files {
        fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        fs::write(root.join(file), text).unwrap();
    }
    let folder = VaultFolder::open(&root).unwrap();
    (root, folder)
}

fn put(folder: &VaultFolder, at: &str, text: &str, expect: Expect) -> Result<Look, FolderError> {
    let mut staged = folder.stage(&path(at))?;
    staged.write_all(text.as_bytes()).unwrap();
    staged.place(expect, 1_000)
}

fn read(folder: &VaultFolder, at: &str) -> String {
    let mut text = String::new();
    folder.open(&path(at)).unwrap().read_to_string(&mut text).unwrap();
    text
}

#[test]
fn the_folder_answers_in_the_words_of_the_engine() {
    let (_root, folder) = folder("replica-folder", &[("a.md", "a"), ("sub/b.md", "b")]);
    let all = Rules::parse([".trash/"]).unwrap();
    let look = put(&folder, "sub/new.md", "new", Expect::Absent).unwrap();
    assert_eq!(folder.look(&path("sub/new.md")), Ok(Some(look)));
    assert_eq!((look.size, look.mtime_ns), (3, 1_000_000_000));
    assert_eq!(folder.look_at(&[path("sub/new.md")], &all).unwrap().files, [(path("sub/new.md"), look)]);
    let taken = |p: &str| Err(FolderError::Taken(path(p)));
    assert_eq!(put(&folder, "A.md", "x", Expect::Absent), taken("A.md"));
    assert_eq!(put(&folder, "a.md/x.md", "x", Expect::Absent), taken("a.md/x.md"));
    assert_eq!(put(&folder, "a.md", "x", Expect::Holds(sum("b"))), Err(FolderError::Changed(path("a.md"))));
    put(&folder, "a.md", "x", Expect::Holds(sum("a"))).unwrap();
    assert_eq!(read(&folder, "a.md"), "x");
    assert_eq!(folder.rename(&path("a.md"), &path("sub/b.md"), sum("x")), taken("sub/b.md"));
    let moved = folder.rename(&path("a.md"), &path("c/A.md"), sum("x")).unwrap();
    assert_eq!(folder.look(&path("c/A.md")), Ok(Some(moved)));
    assert_eq!(folder.trash(&path("c/A.md"), sum("a")), Err(FolderError::Changed(path("c/A.md"))));
    folder.trash(&path("c/A.md"), sum("x")).unwrap();
    assert_eq!(folder.trash(&path("c/A.md"), sum("x")), Err(FolderError::NotFound(path("c/A.md"))));
    assert_eq!(folder.open(&path("c/A.md")).err(), Some(FolderError::NotFound(path("c/A.md"))));
    let mut seen: Vec<_> = folder.scan(&all).unwrap().files.into_iter().map(|(p, _)| p.to_string()).collect();
    seen.sort();
    assert_eq!(seen, ["sub/b.md", "sub/new.md"]);
    #[cfg(unix)]
    {
        let long = path(&format!("{}.md", "x".repeat(300)));
        assert_eq!(folder.stage(&long).err(), Some(FolderError::CannotHold(long)));
    }
}

/// A disk unplugged leaves an empty folder where it was mounted: no file of the vault was deleted.
#[test]
fn another_folder_in_its_place_is_not_the_vault() {
    let (root, folder) = folder("replica-gone", &[("v/a.md", "a")]);
    let vault = root.join("v");
    assert!(folder.scan(&Rules::parse([""]).unwrap()).is_ok());
    let folder = VaultFolder::open(&vault).unwrap();
    let staged = folder.stage(&path("b.md")).unwrap();
    fs::rename(&vault, root.join("away")).unwrap();
    for empty in [false, true] {
        if empty {
            fs::create_dir(&vault).unwrap();
        }
        let rules = Rules::parse([""]).unwrap();
        assert_eq!(folder.scan(&rules), Err(FolderError::Gone));
        assert_eq!(folder.look_at(&[path("a.md")], &rules), Err(FolderError::Gone));
        assert_eq!(folder.look(&path("a.md")), Err(FolderError::Gone));
        assert_eq!(folder.open(&path("a.md")).err(), Some(FolderError::Gone));
        assert_eq!(folder.stage(&path("x/a.md")).err(), Some(FolderError::Gone));
        assert_eq!(folder.rename(&path("a.md"), &path("b.md"), sum("a")), Err(FolderError::Gone));
        assert_eq!(folder.trash(&path("a.md"), sum("a")), Err(FolderError::Gone));
    }
    assert_eq!(staged.place(Expect::Absent, 0), Err(FolderError::Gone));
    assert_eq!(fs::read_dir(&vault).unwrap().count(), 0, "nothing was written there");
    fs::remove_dir(&vault).unwrap();
    assert_eq!(VaultFolder::open(&vault).err(), Some(FolderError::Gone));
}

#[test]
fn git_at_work_is_seen_in_its_folder_wherever_it_is() {
    let (root, folder) = folder("replica-git", &[("a.md", "a")]);
    assert_eq!(folder.busy(), None);
    let git = |args: &[&str]| {
        let mut git = Command::new("git");
        git.args(["-c", "user.name=t", "-c", "user.email=t@example.org", "-c", "commit.gpgsign=false"]);
        assert!(git.arg("-C").arg(&*root).args(args).output().unwrap().status.success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "a.md"]);
    git(&["commit", "-qm", "one"]);
    git(&["worktree", "add", "-q", "tree"]);
    assert_eq!(folder.busy(), None);
    fs::write(root.join(".git/MERGE_HEAD"), "x").unwrap();
    assert_eq!(folder.busy(), Some(Busy::Merge));
    fs::remove_file(root.join(".git/MERGE_HEAD")).unwrap();
    let tree = VaultFolder::open(&root.join("tree")).unwrap();
    assert_eq!(tree.busy(), None);
    fs::write(root.join(".git/worktrees/tree/index.lock"), "").unwrap();
    assert_eq!((tree.busy(), folder.busy()), (Some(Busy::Locked), None));
}

#[test]
fn a_lock_left_by_a_killed_git_does_not_stop_sync_for_ever() {
    let (root, folder) = folder("replica-lock", &[(".git/index.lock", "")]);
    let date = |date: SystemTime| {
        fs::File::options().write(true).open(root.join(".git/index.lock")).unwrap().set_modified(date).unwrap();
    };
    assert_eq!(folder.busy(), Some(Busy::Locked));
    date(SystemTime::now() + Duration::from_secs(5_000));
    assert_eq!(folder.busy(), Some(Busy::Locked));
    date(SystemTime::now() - Duration::from_secs(601));
    assert_eq!(folder.busy(), None);
    fs::create_dir(root.join(".git/rebase-merge")).unwrap();
    assert_eq!(folder.busy(), Some(Busy::Rebase));
}

/// The vault is a folder of a larger repository: its files hold the markers of a merge all the same.
#[test]
fn git_is_seen_at_work_from_a_folder_of_its_repository() {
    let (root, _) = folder("replica-folder-in-repository", &[("repo/Notes/a.md", "a"), ("repo/.git/HEAD", "")]);
    let notes = VaultFolder::open(&root.join("repo/Notes")).unwrap();
    assert_eq!(notes.busy(), None);
    fs::write(root.join("repo/.git/MERGE_HEAD"), "").unwrap();
    assert!(notes.busy().is_some());
}
