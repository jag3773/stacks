//! Copies that cannot be used, commands that fail, and a program killed on the way.

use super::{crashing::Failure, *};

#[test]
fn a_missing_tablet_folder_is_a_clear_error() {
    let s = setup_with(|settings| settings.tablet_folder = "/unplugged".into());
    assert!(s.send().unwrap_err().to_string().contains("doesn't exist or isn't reachable"));
    assert!(s.check().is_err());
    assert!(!run(s.round_trip().check_one(NAME)).unwrap(), "the watch says nothing");
    let s = setup_with(|settings| settings.tablet_folder = " ".into());
    assert!(s.send().unwrap_err().to_string().contains("set a tablet folder"));
}

#[test]
fn a_note_without_a_pdf_has_nothing_to_send() {
    let s = setup();
    s.vault.disk.put(NOTE, "---\ncitekey: smith2020\n---\n");
    assert!(s.send().unwrap_err().to_string().contains("has no PDF to send"));
}

#[test]
fn a_file_that_never_stops_changing_is_left_for_later() {
    let mut s = setup();
    s.send().unwrap();
    let before = s.record();
    s.tablet(HIGHLIGHTED);
    s.host.never_settles = true;
    assert_eq!(s.check().unwrap(), 0);
    assert_eq!(s.text(PDF), CLEAN);
    assert_eq!(s.record(), before, "it is still expected");
}

#[test]
fn a_copy_that_cannot_be_opened_never_replaces_the_one_of_the_vault() {
    let s = setup();
    s.send().unwrap();
    for (half, why) in [("%PDF-1.7\nhalf synced", "isn't a readable PDF yet"), ("", "isn't a complete PDF yet")] {
        s.tablet(half);
        assert_eq!(s.check().unwrap(), 0);
        assert_eq!(s.text(PDF), CLEAN);
        assert!(s.ui.told(why));
    }
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1, "once it is whole it comes back");
}

#[test]
fn one_file_that_fails_does_not_stop_the_others() {
    let s = setup_with(|settings| settings.tablet_adopt_unknown = true);
    s.vault.disk.put("References/attachments/a.pdf", CLEAN);
    s.vault.disk.put("References/a.md", "---\npdf: \"[[a.pdf]]\"\n---\n");
    s.host.put("a.pdf", "not a PDF");
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert!(s.ui.told("a.pdf couldn't be brought back"));
}

#[test]
fn the_users_command_works_on_a_returned_pdf_before_it_is_filed() {
    let mut s = setup_with(|settings| settings.pre_extraction_command = "expand {in} {out}".into());
    s.host.program = Some(Box::new(|host, command| {
        let (input, output) = paths_of(command);
        let bytes = host.files.lock().unwrap()[&input].0.clone();
        host.write(&output, &[&bytes[..], b"\n%expanded"].concat());
        (Some(0), String::new())
    }));
    s.send().unwrap();
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(PDF), format!("{HIGHLIGHTED}\n%expanded"));
    assert_eq!(s.prop("highlights"), "2");
    assert_eq!(s.check().unwrap(), 0, "that it differs from the tablet's is no new return");
    assert!(s.host.files.lock().unwrap().keys().all(|p| p.starts_with(TABLET)), "no temporary file stays");
}

#[test]
fn a_command_that_fails_is_told_and_the_pdf_is_taken_as_it_came() {
    let cases: [(Option<i32>, &str, &[u8], &str); 4] = [
        (Some(3), " boom\n", b"", "exited with 3: boom"),
        (None, "", b"", "timed out: (no output)"),
        (Some(0), "", b"no PDF", "did not produce a PDF"),
        (Some(0), "", b"%PDF-1.7 half", "isn't a readable PDF"),
    ];
    for (code, log, written, why) in cases {
        let mut s = setup_with(|settings| settings.pre_extraction_command = "x {in} {out}".into());
        s.host.program = Some(Box::new(move |host, command| {
            if !written.is_empty() {
                host.write(&paths_of(command).1, written);
            }
            (code, log.to_string())
        }));
        s.send().unwrap();
        s.tablet(HIGHLIGHTED);
        assert_eq!(s.check().unwrap(), 1);
        assert_eq!(s.text(PDF), HIGHLIGHTED);
        assert!(s.ui.told(why), "{why}: {:?}", s.ui.notices.lock().unwrap());
    }
}

#[test]
fn a_change_of_the_vault_while_the_command_runs_is_never_overwritten() {
    let mut s = setup_with(|settings| settings.pre_extraction_command = "x {in} {out}".into());
    let vault = s.vault.clone();
    s.host.program = Some(Box::new(move |_, _| {
        vault.disk.put(PDF, ONE);
        (Some(0), String::new())
    }));
    s.send().unwrap();
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 0);
    assert_eq!(s.text(PDF), ONE);
    assert!(s.ui.told("changed in the vault while it was being brought back"));
}

#[test]
fn a_tablet_copy_saved_while_the_new_one_is_sent_is_not_overwritten() {
    let mut s = setup();
    s.send().unwrap();
    s.vault.disk.put(PDF, ONE);
    // Every look sees a newer file, so it is not the one that was read.
    s.host.never_settles = true;
    assert!(s.send().unwrap_err().to_string().contains("has changes that aren't in the vault yet"));
    assert_eq!(s.host.text(NAME).unwrap(), CLEAN);
}

#[test]
fn an_extraction_that_fails_is_told_and_the_pdf_is_home() {
    let mut s = setup();
    s.extraction.fails = true;
    s.send().unwrap();
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 1);
    assert_eq!(s.text(PDF), HIGHLIGHTED);
    assert!(s.ui.told("extraction failed: ") && s.ui.told("no room"));
}

/// Every version of the PDF the user could miss: in the vault, in its trash, or on the tablet.
fn versions(s: &Setup) -> Vec<String> {
    let paths = s.vault.disk.paths().into_iter().filter(|p| p.ends_with(".pdf"));
    paths.filter_map(|p| s.vault.disk.text(&p)).chain(s.host.text(NAME)).collect()
}

#[test]
fn a_program_killed_anywhere_loses_no_copy_and_the_next_one_finishes() {
    for conflict in [false, true] {
        let ready = || {
            let s = setup();
            s.send().unwrap();
            if conflict {
                s.vault.disk.put(PDF, ONE);
            }
            s.tablet(HIGHLIGHTED);
            s.ui.choose(ConflictChoice::Tablet);
            s
        };
        let whole = ready();
        whole.vault.heal();
        assert_eq!(whole.check().unwrap(), 1);
        for failure in [Failure::Kill, Failure::Once] {
            for at in 0..whole.vault.count() {
                let s = ready();
                s.vault.heal();
                s.vault.fail_at(at, failure);
                let _ = s.check();
                s.vault.heal();
                let ours = if conflict { ONE } else { HIGHLIGHTED };
                assert!(versions(&s).iter().any(|v| v == ours), "{failure:?} at {at}");
                // The next launch.
                let settings = library::settings::load(&s.vault.disk).unwrap();
                let next = open(s.vault.clone(), settings, s.host);
                next.ui.choose(ConflictChoice::Tablet);
                next.check().unwrap();
                assert_eq!(next.text(PDF), HIGHLIGHTED, "{failure:?} at {at}");
                let filed = (next.prop("status"), next.prop("highlights")) == ("reviewing".into(), "2".into());
                // The disk refused the note once, and the user was told so.
                let told = s.ui.told("its status was not set") || s.ui.told("extraction failed");
                assert!(filed || failure == Failure::Once && told, "{failure:?} at {at}");
                assert_eq!(next.record().external_hash, sha256(HIGHLIGHTED.as_bytes()), "{failure:?} at {at}");
                assert!(versions(&next).iter().any(|v| v == ours), "{failure:?} at {at}");
                assert_eq!(next.check().unwrap(), 0);
            }
        }
    }
}
