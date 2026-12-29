use library::{library::Naming, properties::PropertyKey, traits::LibraryError};

use super::*;

const PDF: &str = "%PDF\nstartxref\n0\n%%EOF";

fn attach(s: &Setup, note: &str, file: &str, known: &Naming) -> Result<String, LibraryError> {
    run(async { s.library.exclusive().await?.attach(&path(note), &path(file), known) }).map(|p| p.to_string())
}

#[test]
fn attachment_names_use_author_and_year_from_the_note() {
    let note = "---\ncitekey: key\ntitle: Example Book\nauthors: [\"[[Ada Lovelace]]\"]\nyear: 1843\n---\n";
    let s = setup(&[("References/key.md", note), ("Inbox/scan.pdf", PDF)], |s| {
        s.attachment_filename_format = "{{author}}-{{year}}-{{title}}".into();
    });
    let filed = attach(&s, "References/key.md", "Inbox/scan.pdf", &Naming::default()).unwrap();
    assert_eq!(filed, "References/attachments/Lovelace-1843-Example Book.pdf");
    assert_eq!(s.text(&filed), PDF);
}

#[test]
fn attachment_names_honour_custom_property_names() {
    let note = "---\ncitekey: key\nname: Example Book\ncreator: Lovelace, Ada\ndate: 1843-01-01\n---\n";
    let s = setup(&[("References/key.md", note), ("Inbox/scan.PDF", PDF)], |s| {
        s.attachment_filename_format = "{{author}}-{{year}}-{{title}}".into();
        let names = [(PropertyKey::Authors, "creator"), (PropertyKey::Year, "date"), (PropertyKey::Title, "name")];
        for (key, name) in names {
            s.property_names.set(key, name);
        }
    });
    let filed = attach(&s, "References/key.md", "Inbox/scan.PDF", &Naming::default()).unwrap();
    assert_eq!(filed, "References/attachments/Lovelace-1843-Example Book.PDF", "the extension is kept as spelled");
}

/// A PDF that makes a new note is named from what was looked up, before the index knows the note; so is a
/// second one for the same note.
#[test]
fn files_of_a_brand_new_note_are_named_from_its_metadata() {
    let s = setup(&[("Inbox/a.pdf", "a"), ("Inbox/b.pdf", "b")], |s| {
        s.attachment_filename_format = "{{author}}-{{year}}-{{citekey}}".into();
    });
    s.vault.freeze_index();
    let data = book("Fresh Paper");
    let known = Naming::from(&data);
    let note = run(async { s.library.exclusive().await?.create(&data, "queued") }).unwrap();
    let filed = ["Inbox/a.pdf", "Inbox/b.pdf"].map(|f| attach(&s, note.as_str(), f, &known).unwrap());
    let name = "References/attachments/Lovelace-1843-lovelaceFreshPaper1843";
    assert_eq!(filed, [format!("{name}.pdf"), format!("{name} 1.pdf")]);
    assert_eq!(s.list(note.as_str(), "attachments").len(), 2);
}

#[test]
fn attachment_links_include_the_path_when_the_name_is_not_unique() {
    let s = with(&[
        ("References/key.md", "---\ncitekey: key\ntitle: T\n---\n"),
        ("References/key.pdf", "another"),
        ("Inbox/new.pdf", PDF),
    ]);
    let filed = attach(&s, "References/key.md", "Inbox/new.pdf", &Naming::default()).unwrap();
    assert_eq!(filed, "References/attachments/key.pdf");
    // Attaching it again adds nothing.
    assert_eq!(attach(&s, "References/key.md", &filed, &Naming::default()).unwrap(), filed);
    assert_eq!(s.list("References/key.md", "attachments"), ["[[References/attachments/key.pdf]]"]);
    assert_eq!(s.prop("References/key.md", "pdf"), None);
    let link = s.library.resolve_link("[[References/attachments/key.pdf]]", &path("References/key.md"));
    assert_eq!(link, Some(path(&filed)));
    assert_eq!(s.text("References/key.pdf"), "another");
}

#[test]
fn a_unique_name_keeps_a_short_link() {
    let s = with(&[("References/key.md", "---\ncitekey: key\n---\n"), ("Inbox/new.pdf", PDF)]);
    attach(&s, "References/key.md", "Inbox/new.pdf", &Naming::default()).unwrap();
    assert_eq!(s.text("References/key.md"), "---\ncitekey: key\nattachments:\n  - \"[[key.pdf]]\"\n---\n");
}

#[test]
fn the_main_file_is_the_attachment_in_the_most_preferred_format() {
    let note = "---\ncitekey: k\nattachments: [\"[[extra.zip]]\", \"[[missing.pdf]]\", \"[[Book.EPUB|Ebook]]\", \
                \"[[scan.pdf#page=2]]\", \"[[other.pdf]]\"]\n---\n";
    let files = ["extra.zip", "Book.EPUB", "scan.pdf", "other.pdf"].map(|f| format!("References/attachments/{f}"));
    let mut all = vec![("References/k.md", note)];
    all.extend(files.iter().map(|f| (f.as_str(), "x")));
    let s = with(&all);
    let k = path("References/k.md");
    let found = s.library.attachment_files(&k);
    assert_eq!(found.iter().map(|f| f.to_string()).collect::<Vec<_>>(), files, "a broken link is skipped");
    let main = |formats: &[&str]| {
        s.library.set_settings(Settings { preferred_formats: texts(formats), ..Settings::default() });
        (s.library.main_attachment(&k).unwrap().name().to_string(), s.library.pdf_of(&k).unwrap().name().to_string())
    };
    assert_eq!(main(&["pdf", "epub"]), ("scan.pdf".into(), "scan.pdf".into()));
    assert_eq!(main(&["epub", "pdf"]), ("Book.EPUB".into(), "scan.pdf".into()), "PDF features still find the PDF");
    assert_eq!(main(&["docx"]).0, "extra.zip", "no preferred format: the first file");
}

#[test]
fn the_old_pdf_property_is_read_as_the_first_attachment_and_never_written() {
    let s = with(&[
        ("References/attachments/old.pdf", "x"),
        ("References/attachments/new.pdf", "x"),
        ("Inbox/x.pdf", "x"),
        ("References/k.md", "---\npdf: \"[[old.pdf]]\"\nattachments: [\"[[new.pdf]]\", \"[[old.pdf]]\"]\n---\n"),
        ("References/j.md", "---\npdf: \"[[old.pdf]]\"\nattachments: [\"[[new.pdf]]\"]\n---\n"),
    ]);
    for note in ["References/k.md", "References/j.md"] {
        let note = path(note);
        assert_eq!(s.library.attachment_values(&s.library.properties(&note)), ["[[old.pdf]]", "[[new.pdf]]"]);
        assert_eq!(s.library.pdf_of(&note).unwrap().name(), "old.pdf");
    }
    // Another file leaves the old property alone, and a PDF is not put before it.
    s.library.link_attachment(&path("References/j.md"), &path("Inbox/x.pdf"), true).unwrap();
    assert_eq!(s.prop("References/j.md", "pdf").as_deref(), Some("[[old.pdf]]"));
    assert_eq!(s.list("References/j.md", "attachments"), ["[[new.pdf]]", "[[x.pdf]]"]);
}

#[test]
fn a_filed_file_goes_first_only_when_the_note_has_none_in_its_format() {
    let s = with(&[
        ("References/attachments/k.epub", "x"),
        ("References/attachments/k-extras.pdf", "x"),
        ("References/k.md", "---\ncitekey: k\nattachments: \"[[k.epub]]\"\n---\n"),
        ("Inbox/a.pdf", "x"),
        ("Inbox/b.pdf", "x"),
        ("Inbox/c.zip", "x"),
    ]);
    let link = |file: &str, primary| s.library.link_attachment(&path("References/k.md"), &path(file), primary).unwrap();
    assert!(link("Inbox/a.pdf", true));
    assert_eq!(s.list("References/k.md", "attachments"), ["[[a.pdf]]", "[[k.epub]]"]);
    assert!(link("Inbox/b.pdf", true) && link("Inbox/c.zip", false));
    let all = ["[[a.pdf]]", "[[k.epub]]", "[[b.pdf]]", "[[c.zip]]"];
    assert_eq!(s.list("References/k.md", "attachments"), all, "a second PDF goes last");
    assert!(!link("Inbox/b.pdf", true), "linked once");
}

#[test]
fn new_bytes_are_saved_under_a_free_name_and_linked() {
    let s = with(&[("References/k.md", "---\ncitekey: k\n---\nbody"), ("References/attachments/K.pdf", "old")]);
    let new = run(async {
        s.library.exclusive().await?.attach_new(&path("References/k.md"), b"new", "pdf", &Naming::default())
    });
    assert_eq!(new, Ok(path("References/attachments/k 1.pdf")));
    assert_eq!(s.text("References/attachments/K.pdf"), "old");
    assert_eq!(s.list("References/k.md", "attachments"), ["[[k 1.pdf]]"]);
}

#[test]
fn a_file_with_the_same_bytes_is_already_filed() {
    let s = with(&[
        ("References/k.md", "---\ncitekey: k\nattachments: [\"[[other.pdf]]\"]\n---\n"),
        ("References/attachments/k.pdf", "one"),
        ("References/attachments/other.pdf", "two"),
        ("Inbox/one.pdf", "one"),
        ("Inbox/two.pdf", "two"),
        ("Inbox/two.epub", "two"),
        ("Inbox/three.pdf", "three"),
    ]);
    let found = |file: &str| {
        run(async {
            s.library.exclusive().await?.already_filed(&path("References/k.md"), &path(file), &Naming::default())
        })
        .unwrap()
        .map(|p| p.name().to_string())
    };
    assert_eq!(found("Inbox/one.pdf").as_deref(), Some("k.pdf"), "at the name it would get");
    assert_eq!(found("Inbox/two.pdf").as_deref(), Some("other.pdf"), "among the note's files");
    assert_eq!((found("Inbox/two.epub"), found("Inbox/three.pdf")), (None, None));
}

// Half-way failures.

#[test]
fn a_file_whose_link_cannot_be_written_goes_back_where_it_was() {
    let s = with(&[("References/k.md", "---\ncitekey: k\n---\n"), ("Inbox/a.pdf", PDF)]);
    s.vault.disk.fail(Op::Write, "References/k.md", LibraryError::Io("read-only".into()));
    let before = s.paths();
    let failed = attach(&s, "References/k.md", "Inbox/a.pdf", &Naming::default());
    assert_eq!(failed, Err(LibraryError::Io("read-only".into())));
    assert_eq!(s.paths(), before);
    let failed = run(async {
        s.library.exclusive().await?.attach_new(&path("References/k.md"), b"x", "pdf", &Naming::default())
    });
    assert_eq!(failed, Err(LibraryError::Io("read-only".into())));
    assert_eq!(s.paths(), before);
    assert_eq!(s.vault.disk.trashed(), ["References/attachments/k.pdf"], "what was saved is in the trash");
}

/// It cannot go back either: the message says where the file is.
#[test]
fn a_file_that_cannot_go_back_is_named_in_the_error() {
    let s = with(&[("References/k.md", "---\ncitekey: k\n---\n"), ("Inbox/a.pdf", PDF)]);
    s.vault.disk.fail(Op::Write, "References/k.md", LibraryError::Io("read-only".into()));
    s.vault.disk.fail(Op::Rename, "References/attachments/k.pdf", LibraryError::Io("busy".into()));
    let Err(LibraryError::Io(why)) = attach(&s, "References/k.md", "Inbox/a.pdf", &Naming::default()) else { panic!() };
    assert!(why.contains("References/attachments/k.pdf") && why.contains("read-only"), "{why}");
}

#[test]
fn a_note_that_cannot_be_edited_keeps_its_file_in_the_inbox() {
    let broken = "---\ncitekey: k\ntitle: a: b\n---\n";
    let s = with(&[("References/k.md", broken), ("Inbox/a.pdf", PDF)]);
    let failed = attach(&s, "References/k.md", "Inbox/a.pdf", &Naming::default());
    assert!(matches!(failed, Err(LibraryError::Invalid(_))));
    assert!(s.vault.disk.log().is_empty(), "nothing was touched");
}
