//! Sending a PDF, and its plain return.

use super::*;

#[test]
fn a_pdf_is_sent_comes_back_with_highlights_and_is_filed() {
    let s = setup();
    assert!(s.send().unwrap().contains("smith2020.pdf was sent"));
    assert_eq!(s.host.text(NAME).unwrap(), CLEAN);
    assert_eq!(s.record().attachment, PDF);
    assert_eq!(s.record().sent_at, "2026-01-31T00:00:00.000Z");
    assert!(s.send().unwrap().contains("already in the tablet folder"));
    assert_eq!(s.check().unwrap(), 0, "nothing changed yet");

    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(PDF), HIGHLIGHTED);
    assert_eq!((s.prop("status"), s.prop("highlights")), ("reviewing".into(), "2".into()));
    assert!(s.text(NOTE).ends_with("---\n# Smith\n\nMy own thoughts.\n"));
    assert_eq!(s.record().returned_at.as_deref(), Some("2026-01-31T00:00:05.000Z"));
    assert!(s.ui.told("2 annotations written to smith2020"));
    assert!(s.vault.disk.trashed().is_empty(), "nothing was lost, so nothing is kept");
    assert_eq!(s.check().unwrap(), 0, "brought back once");
}

#[test]
fn a_send_never_overwrites_reading_that_has_not_come_back() {
    let s = setup();
    s.send().unwrap();
    s.tablet(HIGHLIGHTED);
    assert!(s.send().unwrap_err().to_string().contains("has changes that aren't in the vault yet"));
    assert_eq!(s.host.text(NAME).unwrap(), HIGHLIGHTED);
    // Nor a file Stacks never sent.
    let other = setup();
    other.tablet(HIGHLIGHTED);
    assert!(other.send().unwrap_err().to_string().contains("has changes"));
    assert_eq!(other.host.text(NAME).unwrap(), HIGHLIGHTED);
}

#[test]
fn a_send_of_an_edited_pdf_replaces_a_copy_that_did_not_change() {
    let s = setup();
    s.send().unwrap();
    s.vault.disk.put(PDF, ONE);
    s.send().unwrap();
    assert_eq!(s.host.text(NAME).unwrap(), ONE);
}

#[test]
fn a_renamed_attachment_is_found_by_the_rename() {
    let s = setup();
    s.send().unwrap();
    let new = "References/attachments/renamed.pdf";
    s.vault.disk.rename(&path(PDF), &path(new)).unwrap();
    s.renamed(PDF, new);
    assert_eq!(s.record().attachment, new);
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(new), HIGHLIGHTED);
}

#[test]
fn a_renamed_folder_takes_its_records_along() {
    let s = setup();
    s.send().unwrap();
    s.renamed("References", "Sources");
    let rec = s.record();
    assert_eq!((&*rec.attachment, &*rec.note), ("Sources/attachments/smith2020.pdf", "Sources/smith2020.md"));
    s.renamed("Sour", "Other");
    assert_eq!(s.record(), rec, "a name that only begins the same");
}

#[test]
fn an_attachment_renamed_while_the_program_was_closed_is_found_by_its_content() {
    let s = setup();
    s.send().unwrap();
    let mut settings = Settings::clone(&s.library.settings());
    let rec = settings.tablet_sent.get_mut(NAME).unwrap();
    rec.attachment = "References/attachments/gone.pdf".into();
    rec.note = "References/gone.md".into();
    settings.save(&s.vault.disk).unwrap();
    s.library.set_settings(settings);
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(PDF), HIGHLIGHTED);
    assert_eq!(s.record().attachment, PDF);
    assert_eq!(s.prop("highlights"), "2");
}

#[test]
fn the_record_stays_under_the_tablet_name_through_several_returns() {
    let s = setup();
    s.send().unwrap();
    let new = "References/attachments/renamed.pdf";
    s.vault.disk.rename(&path(PDF), &path(new)).unwrap();
    s.vault.disk.put(NOTE, NOTE_TEXT.replace("[[smith2020.pdf]]", "[[renamed.pdf]]"));
    s.renamed(PDF, new);
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.library.settings().tablet_sent.keys().collect::<Vec<_>>(), [NAME]);
    s.tablet(ONE);
    assert_eq!(s.check().unwrap(), 1, "the second return is a plain one");
    assert_eq!(s.ui.asked(), 0);
    assert_eq!(s.text(new), ONE);
    // Sending again keeps that name.
    s.vault.disk.put(new, CLEAN);
    s.tablet(ONE);
    assert!(s.send().unwrap().contains(NAME));
    assert_eq!(s.host.text(NAME).unwrap(), CLEAN);
    assert!(s.host.text("renamed.pdf").is_none());
}

#[test]
fn files_stacks_did_not_send_come_back_only_when_the_user_wants_it() {
    for adopt in [false, true] {
        let s = setup_with(|settings| settings.tablet_adopt_unknown = adopt);
        s.tablet(HIGHLIGHTED);
        s.host.put("unrelated.pdf", CLEAN);
        assert_eq!(s.check().unwrap(), usize::from(adopt));
        assert_eq!(s.text(PDF), if adopt { HIGHLIGHTED } else { CLEAN });
        assert_eq!(s.prop("highlights"), if adopt { "2" } else { "" });
    }
}

#[test]
fn a_file_stacks_did_not_send_that_holds_less_is_a_question() {
    for theirs in [ONE, "%PDF-1.7\nHighlight 700 Key point\nHighlight 600\n%page\n%%EOF"] {
        let s = setup_with(|settings| settings.tablet_adopt_unknown = true);
        s.vault.disk.put(PDF, HIGHLIGHTED);
        s.tablet(theirs);
        assert_eq!(s.check().unwrap(), 0);
        assert_eq!(s.ui.asked(), 1);
        assert_eq!(s.text(PDF), HIGHLIGHTED);
    }
}

#[test]
fn a_return_without_annotations_the_vault_had_leaves_the_old_copy_in_the_trash() {
    let s = setup();
    s.vault.disk.put(PDF, HIGHLIGHTED);
    s.send().unwrap();
    s.tablet(CLEAN);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(PDF), CLEAN);
    assert_eq!(s.vault.disk.trashed(), ["References/attachments/smith2020 (vault copy 2026-01-31).pdf"]);
    assert!(s.ui.told("is in the trash"));
}

#[test]
fn the_watch_looks_at_one_file() {
    let s = setup();
    s.send().unwrap();
    s.tablet(HIGHLIGHTED);
    let look = |name: &str| run(s.round_trip().check_one(name)).unwrap();
    assert!(!look("notes.txt") && !look("absent.pdf"));
    assert!(look(NAME));
    assert!(!look(NAME));
}

#[test]
fn a_check_the_user_asked_for_says_what_it_found() {
    let s = setup();
    in_english(|| run(s.round_trip().check_all(true))).unwrap();
    assert!(s.ui.told("No changed PDFs in the tablet folder"));
}

/// A changed PDF left undecided, or that could not be brought back, is not « No changed PDFs ».
#[test]
fn a_check_that_left_something_does_not_say_nothing_changed() {
    let waiting = "Still waiting for your choice: smith2020.pdf";
    for (case, said) in
        [("later", waiting), ("vault", "stays as it is in the vault"), ("failed", "couldn't be brought back")]
    {
        let s = setup();
        s.send().unwrap();
        match case {
            "failed" => s.tablet("not a PDF"),
            _ => {
                s.vault.disk.put(PDF, ONE);
                s.tablet(HIGHLIGHTED);
                s.ui.choose(if case == "later" { ConflictChoice::Later } else { ConflictChoice::Vault });
            }
        }
        assert_eq!(in_english(|| run(s.round_trip().check_all(true))).unwrap(), 0);
        assert!(!s.ui.told("No changed PDFs in the tablet folder"), "{case}");
        assert!(s.ui.told(said), "{case}");
    }
}
