//! Two copies that both changed: nothing is lost, whatever the user chooses and whatever happens meanwhile.

use super::*;

fn diverged() -> Setup {
    let s = setup();
    s.send().unwrap();
    s.vault.disk.put(PDF, ONE);
    s.tablet(HIGHLIGHTED);
    s
}

#[test]
fn both_copies_are_kept_whichever_is_chosen() {
    for (choice, count, main, copy) in [
        (ConflictChoice::Vault, 0, ONE, Some(("tablet", HIGHLIGHTED))),
        (ConflictChoice::Tablet, 1, HIGHLIGHTED, Some(("vault", ONE))),
        (ConflictChoice::Later, 0, ONE, None),
    ] {
        let s = diverged();
        s.ui.choose(choice);
        assert_eq!(s.check().unwrap(), count, "{choice:?}");
        let info = s.ui.conflicts.lock().unwrap()[0].clone();
        assert_eq!((info.vault.annotations, info.tablet.annotations), (Some(1), Some(2)));
        assert_eq!(s.text(PDF), main);
        match copy {
            None => {
                assert!(s.copies().is_empty());
                s.check().unwrap();
                assert_eq!(s.ui.asked(), 2, "asked again next time");
            }
            Some((which, bytes)) => {
                let name = format!("smith2020 ({which} copy 2026-01-31).pdf");
                assert_eq!(s.copies(), [format!("References/attachments/{name}")]);
                assert_eq!(s.text(&s.copies()[0]), bytes);
                let links = get_property(&s.text(NOTE), "attachments").unwrap().items();
                assert!(links.contains(&format!("[[{name}]]")), "{links:?}");
                assert_eq!(s.check().unwrap(), 0);
                assert_eq!(s.ui.asked(), 1, "not asked again");
            }
        }
    }
}

#[test]
fn a_change_of_the_vault_while_the_question_is_open_is_never_lost() {
    for choice in [ConflictChoice::Tablet, ConflictChoice::Vault] {
        let s = setup();
        s.send().unwrap();
        s.vault.disk.put(PDF, VAULT_EDIT);
        s.tablet(HIGHLIGHTED);
        s.ui.choose(choice);
        let vault = s.vault.clone();
        *s.ui.while_open.lock().unwrap() = Some(Box::new(move || vault.disk.put(PDF, ONE)));
        assert_eq!(s.check().unwrap(), 0);
        assert_eq!(s.text(PDF), ONE);
        assert!(s.copies().is_empty(), "nothing is saved from an old state");
        assert!(s.ui.told("changed in the vault while you were deciding"));
        *s.ui.while_open.lock().unwrap() = None;
        s.ui.choose(ConflictChoice::Later);
        s.check().unwrap();
        assert_eq!(s.ui.asked(), 2);
        assert_eq!(s.ui.conflicts.lock().unwrap()[1].vault.annotations, Some(1));
    }
}

#[test]
fn a_tablet_copy_saved_without_a_change_leaves_the_edit_of_the_vault_an_edit() {
    let s = setup();
    s.send().unwrap();
    let sent = s.record();
    s.vault.disk.put(PDF, VAULT_EDIT);
    s.tablet(CLEAN); // the sync saves the same content again
    assert_eq!(s.check().unwrap(), 0);
    assert_eq!(s.record().vault_hash, sent.vault_hash, "the baseline stays");
    s.tablet(HIGHLIGHTED);
    assert_eq!(s.check().unwrap(), 0);
    assert_eq!(s.ui.asked(), 1, "a conflict, not a plain return");
    assert_eq!(s.text(PDF), VAULT_EDIT);
}

#[test]
fn the_question_holds_nothing_up() {
    let s = diverged();
    let library = s.library.clone();
    *s.ui.while_open.lock().unwrap() = Some(Box::new(move || {
        let turn = futures::FutureExt::now_or_never(library.exclusive());
        assert!(turn.is_some(), "the library is not locked while the user thinks");
    }));
    s.check().unwrap();
    assert_eq!(s.ui.asked(), 1);
}

#[test]
fn a_copy_that_cannot_be_linked_is_not_left_behind() {
    let s = diverged();
    s.ui.choose(ConflictChoice::Tablet);
    s.vault.disk.fail(Op::Write, NOTE, LibraryError::Io("read-only".into()));
    assert_eq!(s.check().unwrap(), 0);
    assert_eq!(s.text(PDF), ONE);
    assert!(s.copies().is_empty());
    assert!(s.ui.told("read-only"));
    s.vault.disk.heal();
    assert_eq!(s.check().unwrap(), 1, "the question comes back");
}
