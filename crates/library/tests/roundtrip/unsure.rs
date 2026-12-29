//! Copies of which it is not sure whose they are, or that hold what the library cannot write in a note.

use super::{crashing::Failure, *};

/// A drawing with the pen: no text, so the library does not extract it.
const INK: &str = "%PDF-1.7\nInk 500\n%%EOF";

fn adopting() -> Setup {
    setup_with(|settings| settings.tablet_adopt_unknown = true)
}

#[test]
fn what_a_file_stacks_did_not_send_replaces_is_in_the_trash() {
    let s = adopting();
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(PDF), HIGHLIGHTED);
    // Only its name said that it was the same document.
    let trashed = s.vault.disk.trashed();
    assert!(matches!(&trashed[..], [one] if one.contains("(vault copy")), "{trashed:?}");
    assert!(s.ui.told("is in the trash"));
}

#[test]
fn a_file_stacks_did_not_send_never_replaces_drawings_unasked() {
    let s = adopting();
    s.vault.disk.put(PDF, INK);
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 0);
    assert_eq!((s.text(PDF).as_str(), s.ui.asked()), (INK, 1));
}

#[test]
fn a_return_without_the_drawings_the_vault_had_leaves_the_old_copy_in_the_trash() {
    let s = setup();
    s.vault.disk.put(PDF, INK);
    s.send().unwrap();
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.vault.disk.trashed().len(), 1);
    assert!(s.ui.told("came back without some of its annotations"));
}

#[test]
fn a_name_two_sources_have_is_brought_back_to_none() {
    let s = adopting();
    let other = "References/attachments/a/smith2020.pdf";
    s.vault.disk.put(other, CLEAN);
    s.vault.disk.put("References/other.md", "---\npdf: \"[[References/attachments/a/smith2020.pdf]]\"\n---\n");
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 0);
    assert_eq!((s.text(PDF).as_str(), s.text(other).as_str()), (CLEAN, CLEAN));
    assert!(s.ui.told("several PDFs of the vault have this name"));
}

#[test]
fn an_attachment_whose_record_is_lost_is_found_by_the_link_of_its_note() {
    let s = setup();
    s.send().unwrap();
    // Renamed and annotated while the program was closed: neither its path nor its content says it.
    s.vault.disk.remove(PDF);
    s.vault.disk.put("References/attachments/renamed.pdf", ONE);
    s.vault.disk.put(NOTE, NOTE_TEXT.replace("smith2020.pdf", "renamed.pdf"));
    s.tablet(HIGHLIGHTED);
    s.ui.choose(ConflictChoice::Tablet);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text("References/attachments/renamed.pdf"), HIGHLIGHTED);
    assert_eq!(s.text(&s.copies()[0]), ONE);
}

#[test]
fn a_name_the_tablet_spells_with_other_accents_is_the_same_file() {
    let s = setup();
    let pdf = "References/attachments/caf\u{e9}.pdf";
    s.vault.disk.put(pdf, CLEAN);
    s.vault.disk.put(NOTE, NOTE_TEXT.replace("smith2020.pdf", "caf\u{e9}.pdf"));
    s.send().unwrap();
    s.host.files.lock().unwrap().clear();
    s.clock.advance(5000);
    s.host.put("cafe\u{301}.pdf", HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(pdf), HIGHLIGHTED);
    assert_eq!(s.library.settings().tablet_sent.len(), 1, "one record");
    assert_eq!(s.check().unwrap(), 0);
}

/// A program for `pre_extraction_command` that makes another PDF of the one it gets.
fn expand(host: &mut FakeHost) {
    host.program = Some(Box::new(|host, command| {
        let (input, output) = paths_of(command);
        let bytes = host.files.lock().unwrap()[&input].0.clone();
        host.write(&output, &[&bytes[..], b"\n%expanded"].concat());
        (Some(0), String::new())
    }));
}

#[test]
fn a_program_killed_after_the_users_command_finishes_without_a_question() {
    let ready = || {
        let mut s = setup_with(|settings| settings.pre_extraction_command = "expand {in} {out}".into());
        expand(&mut s.host);
        s.send().unwrap();
        s.tablet(HIGHLIGHTED);
        s.vault.heal();
        s
    };
    let whole = ready();
    assert_eq!(whole.check().unwrap(), 1);
    let mut asked = 0;
    for at in 0..whole.vault.count() {
        let s = ready();
        s.vault.fail_at(at, Failure::Kill);
        let _ = s.check();
        s.vault.heal();
        let settings = library::settings::load(&s.vault.disk).unwrap();
        let next = open(s.vault.clone(), settings, s.host);
        next.ui.choose(ConflictChoice::Tablet);
        next.check().unwrap();
        assert_eq!(next.text(PDF), format!("{HIGHLIGHTED}\n%expanded"), "at {at}");
        assert_eq!((next.prop("status"), next.prop("highlights")), ("reviewing".into(), "2".into()), "at {at}");
        asked += next.ui.asked();
    }
    // Between the PDF and the record that follows it at once, nothing tells who wrote the PDF.
    assert!(asked <= 3, "{asked} questions about a PDF nobody else changed");
}

#[test]
fn a_file_stacks_did_not_send_is_finished_after_a_kill() {
    let ready = || {
        let s = adopting();
        s.tablet(HIGHLIGHTED);
        s.vault.heal();
        s
    };
    let whole = ready();
    assert_eq!(whole.check().unwrap(), 1);
    let mut unfinished = 0;
    for at in 0..whole.vault.count() {
        let s = ready();
        s.vault.fail_at(at, Failure::Kill);
        let _ = s.check();
        s.vault.heal();
        if s.text(PDF) == HIGHLIGHTED {
            // As on a real disk, what was just written is newer than the tablet's file.
            s.vault.disk.set_modified(PDF, 9_000_000_000_000);
        }
        let settings = library::settings::load(&s.vault.disk).unwrap();
        let next = open(s.vault.clone(), settings, s.host);
        next.check().unwrap();
        assert_eq!(next.text(PDF), HIGHLIGHTED, "at {at}");
        unfinished += usize::from(next.prop("highlights") != "2");
    }
    assert!(unfinished <= 3, "{unfinished} times without its annotations in the note");
}

#[test]
fn two_checks_at_once_bring_a_file_back_once() {
    let s = setup();
    s.send().unwrap();
    s.tablet(HIGHLIGHTED);
    let (all, one) = (s.round_trip(), s.round_trip());
    let (all, one) = run(futures::future::join(all.check_all(false), one.check_one(NAME)));
    assert_eq!((all.unwrap(), one.unwrap()), (1, false));
    assert_eq!(s.text(PDF), HIGHLIGHTED);
}

/// The record of a first send is written after the file: without it, what is read on the tablet would never
/// come back.
#[test]
fn a_first_send_that_was_not_written_down_is_known_again_by_its_content() {
    let whole = setup();
    whole.vault.heal();
    whole.send().unwrap();
    let mut unrecorded = 0;
    for at in 0..whole.vault.count() {
        let s = setup();
        s.vault.heal();
        s.vault.fail_at(at, Failure::Kill);
        let _ = s.send();
        s.vault.heal();
        let settings = library::settings::load(&s.vault.disk).unwrap();
        if s.host.text(NAME).is_none() {
            continue;
        }
        unrecorded += usize::from(settings.tablet_sent.is_empty());
        let next = open(s.vault.clone(), settings, s.host);
        assert_eq!(next.check().unwrap(), 0, "at {at}");
        assert_eq!((next.record().attachment.as_str(), next.prop("status").as_str()), (PDF, "reading"), "at {at}");
        next.tablet(HIGHLIGHTED);
        assert_eq!(next.check().unwrap(), 1, "at {at}");
        assert_eq!(next.text(PDF), HIGHLIGHTED);
    }
    assert!(unrecorded > 0);
}

#[test]
fn a_copy_of_two_attachments_is_known_as_neither() {
    let s = setup();
    s.vault.disk.put("References/attachments/a/smith2020.pdf", CLEAN);
    s.host.put(NAME, CLEAN);
    assert_eq!(s.check().unwrap(), 0);
    assert!(s.library.settings().tablet_sent.is_empty());
}
