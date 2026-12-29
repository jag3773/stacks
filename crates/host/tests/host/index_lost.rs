//! The index is a copy: behind, damaged or deleted, it makes the library slower, never wrong.

use library::{
    library::LinkResolver,
    merge::{merge, plan_merge},
    traits::VaultAccess,
};

use super::*;
use host::IndexLinks;

fn small() -> Disk {
    let notes: Vec<(String, String)> = (0..300)
        .map(|n| {
            (format!("Refs/n{n}.md"), format!("---\nyear: {n}\n---\n[[n{}]] {}\n", (n + 1) % 300, "word ".repeat(40)))
        })
        .collect();
    disk(&notes.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>())
}

fn database(d: &Disk) -> std::path::PathBuf {
    d.index.read(|index| index.file().to_path_buf())
}

/// Garbage over all but the first page: the database still opens.
fn damage(file: &Path) {
    let mut bytes = fs::read(file).unwrap();
    let end = bytes.len();
    assert!(end > 100_000, "the index is in its file: {end}");
    bytes[8192..].fill(0xa5);
    fs::write(file, bytes).unwrap();
}

/// All that the library asks still has its answer.
#[track_caller]
fn works(d: &Disk) {
    let (vault, links) = (d.vault(), IndexLinks::new(d.index.clone()));
    let from = path("Refs/n1.md");
    assert_eq!(links.resolve("n7", &from), Some(path("Refs/n7.md")));
    assert_eq!(vault.properties(&path("Refs/n9.md")).unwrap()[0].1.text(), "9");
    vault.rename_and_relink(&path("Refs/n5.md"), &path("Refs/five.md")).unwrap();
    assert!(d.text("Refs/n4.md").contains("[[five]]"));
    assert_eq!(links.resolve("five", &from), Some(path("Refs/five.md")));
    assert_eq!(links.resolve("n5", &from), None);
    vault.create(&path("Refs/new.md"), b"---\nyear: 1\n---\n").unwrap();
    assert_eq!(links.resolve("new", &from), Some(path("Refs/new.md")));
    assert_eq!(d.names().len(), 301);
    d.index_is_current();
}

#[test]
fn a_damaged_index_is_made_again_at_the_launch() {
    let mut d = small();
    let file = database(&d);
    // The last connection puts the journal of the database in its file.
    d.index = disk(&[]).index;
    damage(&file);
    let index = VaultIndex::open_in(&d.root, &d._cache).unwrap();
    index.catch_up().unwrap();
    d.index = Arc::new(index);
    works(&d);
}

#[test]
fn an_index_damaged_while_the_app_runs_is_made_again() {
    let mut d = small();
    let file = database(&d);
    d.index = disk(&[]).index;
    let index = VaultIndex::open_in(&d.root, &d._cache).unwrap();
    d.index = Arc::new(index);
    damage(&file);
    works(&d);
}

#[test]
fn an_index_deleted_while_the_app_runs_is_not_missed() {
    let d = small();
    fs::remove_dir_all(database(&d).parent().unwrap()).unwrap();
    works(&d);
}

/// Another start of the program finds the index damaged, or of another version, and makes a new file.
#[test]
fn an_index_made_again_by_another_process_is_followed() {
    let d = small();
    let file = database(&d);
    for end in ["", "-wal", "-shm"] {
        fs::remove_file(format!("{}{end}", file.display())).ok();
    }
    let other = VaultIndex::open_in(&d.root, &d._cache).unwrap();
    other.catch_up().unwrap();
    works(&d);
    other.write(|index| index.refresh()).unwrap();
    assert_eq!(other.read(|index| index.resolve("five", &path("Refs/n1.md"))), Some(path("Refs/five.md")));
}

/// A sync brought both notes a moment ago, and the watcher has not told yet.
#[test]
fn a_merge_sees_the_links_to_a_note_the_index_does_not_know() {
    let d = disk(&[("Drafts/essay.md", "As [[late]] says.\n")]);
    put(&d.root, "References/kept.md", "---\ndoi: 10.1000/x\n---\n# T\n");
    put(&d.root, "References/late.md", "---\ndoi: 10.1000/x\n---\n# T\n");
    let shelf = d.shelf(&server::empty());
    let plan = plan_merge(&shelf.library, &path("References/kept.md"), &path("References/late.md")).unwrap();
    assert_eq!(plan.links, [(path("Drafts/essay.md"), 1)]);
    let done = block_on(async { merge(&shelf.library.exclusive().await.unwrap(), &[plan]) });
    assert_eq!((done.merged, done.stopped), (1, None));
    assert_eq!(d.text("Drafts/essay.md"), "As [[kept]] says.\n");
}

/// Another program renamed a PDF and its link: the note still has it, and gets no second one.
#[test]
fn a_file_renamed_by_another_program_is_still_the_note_s() {
    let d = disk(&[
        ("References/a.md", "---\nattachments: [\"[[old.pdf]]\"]\n---\n"),
        ("References/attachments/old.pdf", "%PDF-"),
    ]);
    let shelf = d.shelf(&server::empty());
    let note = path("References/a.md");
    assert_eq!(shelf.library.pdf_of(&note), Some(path("References/attachments/old.pdf")));
    fs::rename(d.root.join("References/attachments/old.pdf"), d.root.join("References/attachments/new.pdf")).unwrap();
    put(&d.root, "References/a.md", "---\nattachments: [\"[[new.pdf]]\"]\n---\n");
    assert_eq!(shelf.library.pdf_of(&note), Some(path("References/attachments/new.pdf")));
}

/// Asks the index for nothing but links, one by one.
struct OneByOne(IndexLinks);

impl LinkResolver for OneByOne {
    fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath> {
        self.0.resolve(link, from)
    }
    fn shares_name(&self, file: &VaultPath) -> bool {
        self.0.shares_name(file)
    }
}

/// A merge skips the notes that name nothing of the one to drop: it finds the same links as when it reads them all.
#[test]
fn a_merge_misses_no_link_whatever_it_is_written_with() {
    let note = |alias: &str| format!("---\naliases: [{alias}]\ndoi: 10.1000/x\n---\n# T\n");
    let (kept, drop) = (note("Kept"), note("\"ΟΔΟΣ/Été\""));
    let d = disk(&[
        ("References/kept.md", kept.as_str()),
        ("References/Smith's café.md", drop.as_str()),
        ("Smith.md", ""),
        ("d/1.md", "[[smith's CAFE\u{301}]]"),
        ("d/2.md", "[a](../References/Smith's%20caf%C3%A9.md)"),
        ("d/3.md", "[a](<References/Smith\\'s café.md>)"),
        ("d/4.md", "[[οδοσ/été|x]] <!-- [[οδος/ÉTÉ]] -->"),
        ("d/5.md", "[[References/Smith's café.md#T]] `[[Smith's café]]`"),
        ("d/6.md", "[[Smith]] and [[café]]"),
        ("d/7.md", "---\nsee: \"[[Smith's café]]\"\n---\n"),
        ("d/8.md", "[a](Smith's café.md)"),
        ("d/9.md", "[[a/b/c/short.md]]"),
        ("a/b/c/other.md", ""),
    ]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("../../../References/Smith's café.md", d.root.join("a/b/c/short.md")).unwrap();
    let shelf = d.shelf(&server::empty());
    let whole = library::library::Library::new(
        Arc::new(d.vault()),
        Arc::new(OneByOne(IndexLinks::new(d.index.clone()))),
        Arc::new(host::LocalClock),
        library::settings::Settings::clone(&shelf.library.settings()),
    );
    let links =
        |library| plan_merge(library, &path("References/kept.md"), &path("References/Smith's café.md")).unwrap().links;
    let found = links(&shelf.library);
    assert_eq!(found, links(&whole));
    let notes: Vec<&str> = found.iter().map(|(note, _)| note.stem()).collect();
    assert_eq!(notes, ["1", "2", "3", "4", "5", "7", "8"]);
}

/// The first reading of a vault says how far it is, and a rename of another program does not wait for its end.
#[test]
fn the_first_reading_says_how_far_it_is() {
    let (d, cache) = (small(), TempDir::new("host-first"));
    let (index, other) = (VaultIndex::open_in(&d.root, &cache).unwrap(), VaultIndex::open_in(&d.root, &cache).unwrap());
    let (mut told, mut free) = (Vec::new(), true);
    index
        .catch_up_with(&mut |progress| {
            told.push(progress.reparsed);
            let start = std::time::Instant::now();
            let file = other.read(|index| index.file().to_path_buf());
            free &= store::relink::renaming_alone(&file).is_some() && start.elapsed().as_secs() < 5;
        })
        .unwrap();
    assert!(told.is_sorted() && told.last() == Some(&300), "{told:?}");
    assert!(free);
    // The next launch reads nothing again.
    index.catch_up_with(&mut |progress| assert_eq!(progress.reparsed, 0)).unwrap();
}
