//! The import of a CSL-JSON, BibTeX or RIS file.

use library::{importers::undo::Stopped, zotero_import::import_report_markdown};

use super::*;

const SMALL_BIB: &str = include_str!("../fixtures/importers/small.bib");

#[test]
fn a_bibtex_import_creates_links_lists_and_reports() {
    let mut s = file_setup(
        "refs/library.bib",
        &[
            ("refs/library.bib", SMALL_BIB),
            ("refs/papers/doe2020.pdf", "%PDF"),
            ("References/My Poe Book.md", "---\nisbn: 978-0143128373\nstatus: reading\n---\n# My Poe Book\n"),
        ],
    );
    s.choices.tag_rules = "Own = owned: true".into();
    s.choices.fallback_status = "queued".into();
    let plan = s.plan().unwrap();
    let preview = import_report_markdown(&plan, &s.choices, None);
    for line in [
        "# BibTeX import",
        "Dry run: nothing written",
        "## Problems in the file (1)",
        "`shorttitle`: 1 record (`doe2020`)",
    ] {
        assert!(preview.contains(line), "{line} in\n{preview}");
    }
    assert!(!preview.contains("Better BibTeX exports"), "no advice about Zotero");

    let done = s.apply(&plan).unwrap();
    let doe = "References/doe2020.md";
    assert_eq!(s.prop(doe, "citekey"), "doe2020");
    assert_eq!(s.list(doe, "authors"), ["[[Jane Doe]]", "[[Hans Müller]]"]);
    assert_eq!(s.prop(doe, "doi"), "10.1000/abc");
    assert_eq!(s.prop(doe, "owned"), "true");
    assert_eq!(s.list(doe, "tags"), ["climate"]);
    assert_eq!(s.prop(doe, "status"), "queued");
    assert_eq!(s.list(doe, "attachments"), ["[[doe2020.pdf]]"], "found from the folder of the .bib file");
    assert!(!s.text(doe).contains("zotero:") && !s.text(doe).contains("\npdf:"));
    let poe = "References/My Poe Book.md";
    assert_eq!(s.prop(poe, "citekey"), "My Poe Book");
    assert_eq!(s.prop(poe, "status"), "reading");
    assert_eq!(s.prop(poe, "title"), "A Book");
    assert_eq!(done.report.as_str(), "Bibliography import 2026-01-31 1200.md");
    let report = s.text(done.report.as_str());
    assert!(report.contains("Stacks never copies files from outside the vault"));
    assert!(report.contains("| · matched by identifier | 1 |"), "{report}");
    assert!(!s.has("References/elsewhere.pdf"), "nothing is copied");
}

#[test]
fn the_same_file_again_changes_nothing() {
    let s = file_setup("library.bib", &[("library.bib", SMALL_BIB), ("papers/doe2020.pdf", "%PDF")]);
    s.import();
    let after = s.files();
    let again = s.plan().unwrap();
    assert_eq!((again.creates.len(), again.updates.len()), (0, 2));
    s.apply(&again).unwrap();
    assert_eq!(s.files(), after);
}

#[test]
fn a_second_format_fills_what_the_first_left_empty() {
    let csl = r#"[{"id": "doe2020", "type": "article-journal", "title": "A Study",
        "author": [{"family": "Doe", "given": "Jane"}], "DOI": "10.1000/abc", "issued": {"date-parts": [[2020]]}}]"#;
    let ris = "TY  - JOUR\nAU  - Doe, Jane\nTI  - A Study\nDO  - 10.1000/ABC\nPY  - 2020\nVL  - 7\nER  - \n";
    let mut s = file_setup("a.json", &[("a.json", csl), ("b.ris", ris)]);
    s.import();
    s.choices.export_path = "b.ris".into();
    s.import();
    assert_eq!(s.prop("References/doe2020.md", "volume"), "7");
}

#[test]
fn a_stopped_import_has_a_backup_and_a_report_and_the_next_one_finishes_it() {
    let bib = ["a", "b", "c"].map(|k| format!("@book{{{k}2000, title = {{Book {k}}}, year = 2000}}\n")).concat();
    let s = file_setup("l.bib", &[("l.bib", &bib)]);
    let done = s.apply_most(&s.plan().unwrap(), 1).unwrap();
    assert_eq!(done.backup.stopped, Some(Stopped { done: 1, total: 3 }));
    assert_eq!(done.backup.created, ["References/a2000.md"]);
    let report = s.text(done.report.as_str());
    assert!(report.contains("Stopped after 1 of 3 notes") && report.contains("| Notes created | 1 |"), "{report}");
    let rerun = s.plan().unwrap();
    assert_eq!((rerun.updates.len(), rerun.creates.len()), (1, 2));
    assert_eq!(s.undo_last().unwrap().trashed, 1);
    assert!(!s.has("References/a2000.md"));
}

#[test]
fn an_interrupted_import_of_works_with_one_title_is_finished_by_the_next() {
    let ris = "TY  - CHAP\nAU  - Doe, Jane\nTI  - Introduction\nPY  - 2020\nER  - \n\
        TY  - CHAP\nAU  - Roe, Rick\nTI  - Introduction\nPY  - 2021\nER  - ";
    let s = file_setup("c.ris", &[("c.ris", ris)]);
    let done = s.apply_most(&s.plan().unwrap(), 1).unwrap();
    assert_eq!(done.backup.created, ["References/doeIntroduction2020.md"]);
    s.import();
    assert_eq!(s.prop("References/roeIntroduction2021.md", "year"), "2021");
    let again = s.plan().unwrap();
    assert!(again.creates.is_empty() && again.report.duplicate_records.is_empty());
    assert_eq!(again.updates.len(), 2);
}

#[test]
fn files_that_are_no_bibliography_are_refused_with_a_reason() {
    let zotero = r#"{"items":[{"itemType":"book","key":"ABCD2345"}]}"#;
    let mut s = file_setup("n.md", &[("n.md", "hello"), ("z.json", zotero), ("bad.json", "{")]);
    for (file, why) in [
        ("n.md", "isn't CSL-JSON, BibTeX or RIS"),
        ("z.json", "Use Import from Zotero"),
        ("bad.json", "bad.json: Not valid JSON"),
        ("missing.bib", "No file at missing.bib"),
        ("../outside.bib", "No file at ../outside.bib"),
        ("", "No file at"),
    ] {
        s.choices.export_path = file.into();
        let e = s.plan().unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
}

/// The file may be anywhere on the computer: nobody has to put it in the vault.
#[test]
fn a_name_that_is_no_file_of_the_vault_leads_to_the_button_that_takes_any() {
    // The second is read as an export of Zotero.
    for file in ["refs.bib", EXPORT_PATH] {
        let e = file_setup(file, &[]).plan().unwrap_err().to_string();
        assert_eq!(e, format!("No file at {file} in your vault. \"Choose a file…\" takes one from any folder."));
    }
}

/// The bytes of a file the user chose elsewhere: the same plan, but for the files it names, sought in the vault only.
#[test]
fn a_file_that_is_not_in_the_vault_gives_the_same_plan() {
    let bib = "@book{a2000, title = {A}, file = {paper.pdf}}";
    let inside = file_setup("l.bib", &[("l.bib", bib), ("PDF/paper.pdf", "%PDF")]);
    let outside = file_setup("", &[("PDF/paper.pdf", "%PDF")]);
    let plan = |name: &str, bytes: &str| {
        in_english(|| file_import::plan_outside(&outside.library, name, bytes.as_bytes(), &outside.choices))
    };
    assert_eq!(plan("l.bib", bib).unwrap().plan, inside.plan().unwrap());
    assert_eq!(plan("a.jpg", "\u{1}").unwrap_err().to_string(), "a.jpg isn't CSL-JSON, BibTeX or RIS.");
    let zotero = |name: &str, bytes: &[u8]| {
        in_english(|| zotero_import::plan_outside(&outside.library, name, bytes, &outside.choices))
    };
    assert!(!zotero("z.json", ZOTERO_EXPORT).unwrap().plan.creates.is_empty());
    for (name, bytes) in [("l.bib", bib), ("a.jpg", "\u{1}")] {
        let why = zotero(name, bytes.as_bytes()).unwrap_err().to_string();
        assert!(why.starts_with(&format!("{name} isn't a Better BibTeX JSON export.")), "{why}");
    }
}

#[test]
fn a_path_of_an_attachment_never_leaves_the_vault() {
    let bib = "@book{a2000, title = {A}, file = {../../outside.pdf}}";
    let s = file_setup("sub/l.bib", &[("sub/l.bib", bib), ("outside.pdf", "%PDF")]);
    assert_eq!(s.plan().unwrap().creates[0].extras.attachments, [path("outside.pdf")], "only its name is looked up");
}

#[test]
fn attachments_are_found_by_path_first_and_then_by_name() {
    let find = |file: &str| {
        let bib = format!("@book{{a2000, title = {{A}}, file = {{{file}}}}}");
        let files =
            [("refs/l.bib", bib.as_str()), ("refs/one/a.pdf", "1"), ("refs/two/a.pdf", "2"), ("papers/été 1.pdf", "3")];
        let s = file_setup("refs/l.bib", &files);
        s.plan().unwrap().creates[0].extras.attachments.iter().map(|p| p.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(find("two/a.pdf"), ["refs/two/a.pdf"]);
    assert_eq!(find("../refs/./one/a.pdf"), ["refs/one/a.pdf"]);
    assert_eq!(find("/home/x/%C3%A9t%C3%A9%201.pdf"), ["papers/été 1.pdf"]);
    assert_eq!(find("e\u{301}te\u{301} 1.pdf"), ["papers/été 1.pdf"], "accents written in two characters");
    assert!(find("https://example.org/a.pdf").is_empty(), "a page of the web is no file of the vault");
    assert!(find("one").is_empty(), "a folder is no attachment");
}

#[test]
fn a_new_note_keeps_the_text_of_the_template_and_its_own_properties() {
    let template = "---\nstatus: from the template\ncssclass: book\n---\n# {{title}}\n\nMine.\n";
    let bib = "@book{a2000, title = {A}, keywords = {x}, note = {<p>A <i>note</i>.</p>}}";
    let mut s = file_setup("l.bib", &[("l.bib", bib), ("t.md", template)]);
    s.choices.fallback_status = "queued".into();
    let mut settings = Settings::clone(&s.library.settings());
    settings.template_path = "t.md".into();
    s.library.set_settings(settings);
    s.import();
    let note = "References/a2000.md";
    assert_eq!((s.prop(note, "cssclass"), s.prop(note, "status")), ("book".into(), "queued".into()));
    assert_eq!(body(&s.text(note)), "# A\n\nMine.\n\n## BibTeX notes\n\nA note.\n");
}
