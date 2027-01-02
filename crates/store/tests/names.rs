#![allow(clippy::disallowed_methods)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use platform::scratch::TempDir;
use store::vault::{free_path, name_taken, rename, rename_note, save, taken_by_other};

const NFC: &str = "Caf\u{e9}.md";
const NFD: &str = "Cafe\u{301}.md";

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn folds(dir: &Path) -> bool {
    fs::write(dir.join("probe"), "").unwrap();
    let folds = dir.join("PROBE").exists();
    fs::remove_file(dir.join("probe")).unwrap();
    folds
}

fn folding(name: &str) -> Option<(TempDir, PathBuf)> {
    let own = TempDir::new(name);
    let dir = match std::env::var_os("STACKS_FOLDING_DIR") {
        Some(base) => PathBuf::from(base).join(own.file_name().unwrap()),
        None => own.to_path_buf(),
    };
    fs::create_dir_all(&dir).unwrap();
    if folds(&dir) {
        return Some((own, dir));
    }
    eprintln!("no disk that ignores case here: skipped");
    None
}

#[test]
fn a_title_that_changes_only_its_case_keeps_the_note() {
    let root = TempDir::new("case-plain");
    let old = root.join("plan.md");
    fs::write(&old, "# plan\n").unwrap();
    let new = save(&root, Some(&old), Some("# plan\n"), true, "# Plan\nmore\n").unwrap().unwrap();
    assert_eq!((new.clone(), names(&root)), (root.join("Plan.md"), vec!["Plan.md".to_string()]));
    assert_eq!(fs::read_to_string(new).unwrap(), "# Plan\nmore\n");
}

#[test]
fn a_disk_that_ignores_case_keeps_the_note() {
    let Some((_own, dir)) = folding("case") else { return };
    let old = dir.join("plan.md");
    fs::write(&old, "# plan\n").unwrap();
    let new = save(&dir, Some(&old), Some("# plan\n"), true, "# Plan\nmore\n").unwrap().unwrap();
    assert_eq!(names(&dir), ["Plan.md"]);
    assert_eq!(fs::read_to_string(&new).unwrap(), "# Plan\nmore\n");
    let back = rename_note(&new, "PLAN").unwrap();
    assert_eq!((names(&dir), fs::read_to_string(&back).unwrap()), (vec!["PLAN.md".into()], "# PLAN\nmore\n".into()));
    let accents = dir.join(NFD);
    fs::write(&accents, "# x\n").unwrap();
    save(&dir, Some(&accents), Some("# x\n"), true, "# Caf\u{e9}\n").unwrap();
    assert_eq!(names(&dir).len(), 2);
    assert_eq!(fs::read_to_string(dir.join(NFC)).unwrap(), "# Caf\u{e9}\n");
}

#[test]
fn a_name_is_taken_whatever_its_accent_encoding() {
    let root = TempDir::new("accents");
    fs::write(root.join(NFD), "first").unwrap();
    fs::write(root.join("other.md"), "# other\n").unwrap();
    assert_eq!(name_taken(&root, "CAF\u{c9}.md"), Some(root.join(NFD)));
    assert!(taken_by_other(&root.join("other.md"), &root.join(NFC)));
    assert!(rename(&root.join("other.md"), &root.join(NFC)).is_err());
    assert_eq!(free_path(&root, "Caf\u{e9}", "md"), root.join("Caf\u{e9} 2.md"));
    let kept = save(&root, Some(&root.join("other.md")), Some("# other\n"), true, "# Caf\u{e9}\n").unwrap().unwrap();
    assert_eq!((kept, names(&root).len()), (root.join("other.md"), 2));
    assert_eq!(fs::read_to_string(root.join(NFD)).unwrap(), "first");
}

#[test]
fn a_twin_in_other_letters_is_not_replaced() {
    let root = TempDir::new("twins");
    if folds(&root) {
        return eprintln!("this disk ignores case: skipped");
    }
    for (from, to) in [("a.md", "A.md"), ("A.md", "a.md")] {
        fs::write(root.join("a.md"), "small").unwrap();
        fs::write(root.join("A.md"), "capital").unwrap();
        assert!(taken_by_other(&root.join(from), &root.join(to)));
        assert!(rename(&root.join(from), &root.join(to)).is_err());
        assert_eq!(names(&root), ["A.md", "a.md"]);
    }
}

#[test]
fn a_title_never_leaves_two_notes_or_none() {
    let root = TempDir::new("title");
    let a = save(&root, None, None, true, "# A\n").unwrap().unwrap();
    platform::atomic::refuse_writes(&root.join("B.md"), true);
    assert!(save(&root, Some(&a), Some("# A\n"), true, "# B\n").is_err());
    platform::atomic::refuse_writes(&root.join("B.md"), false);
    assert_eq!((names(&root), fs::read_to_string(&a).unwrap()), (vec!["A.md".into()], "# A\n".into()));
    let b = save(&root, Some(&a), Some("# A\n"), true, "# B\n").unwrap().unwrap();
    assert_eq!((names(&root), fs::read_to_string(&b).unwrap()), (vec!["B.md".into()], "# B\n".into()));
}
