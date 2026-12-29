//! « Undo » of what the library did, when something happened since.

use super::*;
use crate::views::library::{ask::Ask, batch::Batch};
use ::library::batch::BatchAction;
use futures::channel::oneshot;
use library_batch::Aim;
use library_jobs::Finished;
use store::VaultPath;

fn at(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn reference(root: &Path, name: &str) {
    write(root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\nstatus: unread\n---\nTexte.\n"));
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap()
}

/// Gives a status to these notes, and waits for it.
fn batch(shell: &Entity<Shell>, notes: &[&str], cx: &mut Cx) {
    let notes = notes.iter().map(|note| at(note)).collect();
    shell.update_in(cx, |s, window, cx| s.run_batch(notes, BatchAction::Status("reading".into()), window, cx));
    until("done", cx, |cx| cx.debug_bounds("toast-undo").is_some());
}

/// A job that keeps the library to itself until it is told to end.
pub(super) fn hold(shell: &Entity<Shell>, cx: &mut Cx) -> oneshot::Sender<()> {
    let (send, end) = oneshot::channel::<()>();
    shell.update_in(cx, |s, window, cx| {
        s.start_job(
            "Import",
            window,
            cx,
            |shelf, _| {
                Box::pin(async move {
                    let _turn = shelf.library.exclusive().await?;
                    end.await.ok();
                    Ok(())
                })
            },
            |_, _: Result<(), _>, _, _| None::<Finished>,
        );
    });
    settle(cx);
    send
}

/// Another vault is opened: the way back of the first one goes with it, or it would write its notes in the other.
#[gpui::test]
fn the_way_back_stays_in_its_vault(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "undo-vault");
    reference(&root, "un");
    // A copy of the vault holds the same notes.
    let other = root.join("Copie");
    watch(cx);
    batch(&shell, &["References/un.md"], cx);
    let after = read(&root, "References/un.md");
    write(&other, "References/un.md", &after);
    shell.update_in(cx, |s, window, cx| s.batch_edit(Aim::Here(None), None, window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Batch>().is_some()));
    shell.update_in(cx, |s, window, cx| s.set_vault(other.clone(), window, cx));
    settle(cx);
    watch(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()), "nor does a dialog about the other vault");
    assert!(cx.debug_bounds("toast-undo").is_none());
    assert_eq!(read(&other, "References/un.md"), after);
}

/// Stopped before its turn, or refused as too much waits, the way back is offered again.
#[gpui::test]
fn a_way_back_that_did_not_begin_is_offered_again(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "undo-again");
    reference(&root, "un");
    let before = read(&root, "References/un.md");
    watch(cx);
    batch(&shell, &["References/un.md"], cx);
    let held = hold(&shell, cx);
    click("toast-undo", cx);
    assert!(cx.debug_bounds("toast-undo").is_none());
    let waiting = shell.read_with(cx, |s, _| s.toasts.iter().filter_map(|t| t.job).next_back()).unwrap();
    shell.update_in(cx, |s, window, cx| s.stop_job(waiting, window, cx));
    settle(cx);
    assert!(cx.debug_bounds("toast-undo").is_some(), "stopped");
    let mut ends = Vec::new();
    for _ in 0..8 {
        ends.push(hold(&shell, cx));
    }
    click("toast-undo", cx);
    assert!(cx.debug_bounds("toast-undo").is_some(), "refused");
    held.send(()).unwrap();
    ends.into_iter().for_each(|end| end.send(()).unwrap());
    settle(cx);
    click("toast-undo", cx);
    message(&shell, Tone::Done, "Annulé : 1 comme avant", cx);
    assert_eq!(read(&root, "References/un.md"), before);
}

/// The way back lasts a minute and has no other door than its message: the keys reach it.
#[gpui::test]
fn the_way_back_is_reached_by_the_keys(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "undo-keys");
    reference(&root, "un");
    let before = read(&root, "References/un.md");
    watch(cx);
    command("faire ce que propose le dernier message", cx);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Aucun message")));
    batch(&shell, &["References/un.md"], cx);
    command("faire ce que propose le dernier message", cx);
    message(&shell, Tone::Done, "Annulé : 1 comme avant", cx);
    assert_eq!(read(&root, "References/un.md"), before);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_none()));
}

/// Typed in since, in two panes: what was typed stays, and the others are as before.
#[gpui::test]
fn what_was_typed_since_stays(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "undo-typed");
    ["un", "deux", "trois"].iter().for_each(|name| reference(&root, name));
    let before = read(&root, "References/deux.md");
    watch(cx);
    let note = root.join("References/un.md");
    shell.update_in(cx, |s, window, cx| s.open(&note, window, cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("Avant.");
    batch(&shell, &["References/un.md", "References/deux.md", "References/trois.md"], cx);
    cx.simulate_input("Depuis.");
    // Another program takes one away.
    fs::remove_file(root.join("References/trois.md")).unwrap();
    click("toast-undo", cx);
    until("a report", cx, |cx| cx.debug_bounds("dialog-report").is_some());
    let text = read(&root, "References/un.md");
    assert!(text.contains("status: reading") && text.contains("Avant.") && text.contains("Depuis."), "{text}");
    assert_eq!(read(&root, "References/deux.md"), before);
    assert!(!root.join("References/trois.md").exists(), "a note deleted elsewhere is not made again");
}

/// The way back of an import that did not begin is offered again too, once: a note open cannot be saved, or too much
/// waits.
#[cfg(unix)]
#[gpui::test]
fn the_way_back_of_an_import_is_offered_again(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "undo-import-again");
    reference(&root, "un");
    watch(cx);
    let note = root.join("References/un.md");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note, window, cx));
    settle(cx);
    shell.update(cx, |s, cx| s.say_with(Tone::Done, "importé", Some(Undo::Import), cx));
    let ways = |cx: &mut Cx| {
        settle(cx);
        shell.read_with(cx, |s, _| s.toasts.iter().filter(|toast| toast.undo == Some(Undo::Import)).count())
    };
    let mut ends: Vec<_> = (0..9).map(|_| hold(&shell, cx)).collect();
    click("toast-undo", cx);
    assert_eq!(ways(cx), 1, "refused");
    ends.drain(..).for_each(|end| end.send(()).unwrap());
    settle(cx);
    // Its place is taken by a folder: no save goes through.
    let text = read(&root, "References/un.md");
    fs::remove_file(&note).unwrap();
    fs::create_dir(&note).unwrap();
    cx.simulate_input("Tapé ");
    click("toast-undo", cx);
    assert_eq!(ways(cx), 1, "not saved");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Enregistrez cette note, puis annulez")));
    // Asked from the palette while the message is there: one button is left.
    shell.update_in(cx, |s, window, cx| s.undo_import(window, cx));
    assert_eq!(ways(cx), 1, "twice");
    fs::remove_dir(&note).unwrap();
    fs::write(&note, text).unwrap();
}
