use library::{
    health::Commands,
    maintenance::{check, duplicate_groups, write_report},
    traits::LibraryError,
};

use super::*;

const COMMANDS: Commands = Commands { check: "C", relink: "R", review: "V", merge_current: "M" };
const REPORT: &str = "Stacks health check.md";

#[test]
fn the_check_reads_only_then_writes_just_its_report_beside_the_references() {
    let good = "---\ncitekey: smith2020\ntype: book\ntitle: T\nauthors: [A B]\nyear: 2020\npublisher: P\npdf: \"[[old.pdf]]\"\n---\n";
    let s = with(&[
        ("References/smith2020.md", good),
        ("References/broken.md", "---\ntitle: [unclosed\n---\nBody"),
        ("References/attachments/smith2020.pdf", "%PDF"),
        ("References/attachments/stray.pdf", "%PDF"),
        ("Board.canvas", "{}"),
    ]);
    let r = check(&s.library).unwrap();
    assert!(s.vault.disk.log().is_empty(), "nothing is written");
    assert_eq!(r.broken_properties.iter().map(|b| &b.0).collect::<Vec<_>>(), [&path("References/broken.md")]);
    let (note, pdf) = (path("References/smith2020.md"), path("References/attachments/smith2020.pdf"));
    let [broken] = &r.unresolved_attachments[..] else { panic!("{r:?}") };
    assert_eq!((&broken.path, broken.value.as_str(), &broken.candidate), (&note, "[[old.pdf]]", &Some(pdf.clone())));
    assert_eq!(r.legacy_pdf, [(note.clone(), "[[old.pdf]]".to_string())]);
    let [repair] = &r.repairs[..] else { panic!("{r:?}") };
    assert_eq!((&repair.note, &repair.file), (&note, &Some(pdf.clone())));
    assert_eq!((repair.previous.as_deref(), repair.legacy.as_deref()), (Some("[[old.pdf]]"), Some("[[old.pdf]]")));
    let orphans: Vec<_> = r.orphan_attachments.iter().map(|o| o.path.clone()).collect();
    assert_eq!(orphans, [pdf, path("References/attachments/stray.pdf")]);

    let report = write_report(&s.library, &r, COMMANDS).unwrap();
    assert_eq!(report.as_str(), REPORT);
    let text = s.text(REPORT);
    assert!(text.contains("[[References/broken|broken]]") && text.contains("on 2026-01-31."), "{text}");
    // A second run rewrites the same note.
    assert_eq!(write_report(&s.library, &r, COMMANDS).unwrap(), report);
    assert_eq!(s.vault.disk.paths().len(), 6);
}

#[test]
fn the_check_does_not_overwrite_a_note_of_the_user_at_the_report_path() {
    let mine = "My own notes about the library.\n";
    let s = with(&[(REPORT, mine)]);
    let r = check(&s.library).unwrap();
    let report = write_report(&s.library, &r, COMMANDS).unwrap();
    assert_eq!(report.as_str(), "Stacks health check 1.md");
    assert!(s.text("Stacks health check 1.md").starts_with("---\nstacks: health-check\n---\n# Library health check"));
    // The next run rewrites its own report there, not the user's note.
    assert_eq!(write_report(&s.library, &r, COMMANDS).unwrap(), report);
    assert_eq!(s.text(REPORT), mine);
}

#[test]
fn the_report_goes_beside_a_references_folder_inside_another() {
    let s = setup(&[("Work/Refs/a.md", "---\ncitekey: a\n---\n")], |s| s.references_folder = "/Work/Refs/".into());
    let r = check(&s.library).unwrap();
    assert_eq!(r.checked, 1);
    assert_eq!(write_report(&s.library, &r, COMMANDS).unwrap().as_str(), "Work/Stacks health check.md");
}

#[test]
fn a_report_the_user_makes_theirs_while_it_is_rewritten_is_left_alone() {
    let s = with(&[(REPORT, "---\nstacks: health-check\n---\nold\n")]);
    let r = check(&s.library).unwrap();
    let mine = "---\nstacks: mine\n---\nkept\n";
    s.vault.after_read(move |disk, p| {
        if p.as_str() == REPORT {
            disk.put(REPORT, mine);
        }
    });
    assert_eq!(write_report(&s.library, &r, COMMANDS).unwrap().as_str(), "Stacks health check 1.md");
    assert_eq!(s.text(REPORT), mine);
}

#[test]
fn a_note_that_cannot_be_read_is_a_problem_and_does_not_end_the_check() {
    let s = with(&[("References/a.md", "---\ncitekey: a\n---\n"), ("References/b.md", "---\ncitekey: b\n---\n")]);
    s.vault.disk.put("References/latin1.md", b"caf\xe9");
    s.vault.disk.fail(Op::Read, "References/b.md", LibraryError::Io("disk".into()));
    let r = check(&s.library).unwrap();
    assert_eq!(r.checked, 3);
    let broken: Vec<_> = r.broken_properties.iter().map(|(p, _)| p.stem()).collect();
    assert_eq!(broken, ["b", "latin1"]);
}

#[test]
fn a_link_in_the_text_counts_and_bare_paths_in_properties_do_too() {
    let s = with(&[
        (
            "References/a.md",
            "---\ncitekey: a\nattachments: References/attachments/x.pdf\n---\n[f](attachments/y%20z.png)",
        ),
        ("References/attachments/x.pdf", ""),
        ("References/attachments/y z.png", ""),
    ]);
    assert!(check(&s.library).unwrap().orphan_attachments.is_empty());
}

#[test]
fn duplicates_are_found_by_what_identifies_a_source() {
    let s = with(&[
        ("References/a.md", "---\ndoi: 10.1000/x\n---\n"),
        ("References/b.md", "---\ndoi: https://doi.org/10.1000/X\n---\n"),
        ("References/c.md", "---\ndoi: 10.1000/y\n---\n"),
        ("Elsewhere/d.md", "---\ndoi: 10.1000/x\n---\n"),
    ]);
    let [group] = &duplicate_groups(&s.library).unwrap()[..] else { panic!() };
    assert_eq!(group.paths, ["References/a.md", "References/b.md"].map(path));
}
