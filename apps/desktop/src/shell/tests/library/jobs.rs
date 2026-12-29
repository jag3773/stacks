//! Jobs: one at a time, each with its message, stopped between two notes; and the open notes they rename.

use ::library::{library::KeyInputs, traits::LibraryError};
use futures::channel::oneshot;
use library_jobs::{Finished, Ticker};
use store::VaultPath;

use super::*;

fn said(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<String> {
    settle(cx);
    shell.read_with(cx, |s, _| s.toasts.iter().map(|t| t.text.clone()).collect())
}

/// A job that goes on until `end` is told, and says 40 of 214 at once. What it came to is a message.
fn job(shell: &Entity<Shell>, label: &'static str, cx: &mut Cx) -> (bool, oneshot::Sender<()>) {
    let (send, end) = oneshot::channel::<()>();
    let began = shell.update_in(cx, |s, window, cx| {
        s.start_job(
            label,
            window,
            cx,
            |_, ticker: Ticker| {
                Box::pin(async move {
                    ticker.at(40, 214);
                    end.await.ok();
                    if ticker.stopped() { Err(LibraryError::Cancelled) } else { Ok(ticker) }
                })
            },
            |_, done, _, _| {
                Some(match done {
                    Ok(_) => Finished::said(Tone::Done, "fini"),
                    Err(why) => Finished::said(Tone::Info, format!("arrêté : {why}")),
                })
            },
        )
    });
    (began, send)
}

/// It says how far it is; other messages do not take its place; the next one waits, and a stop is asked, not forced.
#[gpui::test]
fn jobs_follow_each_other_and_say_how_far_they_are(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "jobs");
    let (_, first) = job(&shell, "Import", cx);
    let (_, second) = job(&shell, "Export", cx);
    cx.executor().advance_clock(Duration::from_millis(150));
    assert_eq!(said(&shell, cx), ["Import : 40 sur 214", "Export : attend son tour"]);
    shell.update(cx, |s, cx| {
        s.say(Tone::Busy, "Recherche…", cx);
        s.say(Tone::Info, "trouvé", cx);
    });
    assert_eq!(said(&shell, cx), ["Import : 40 sur 214", "Export : attend son tour", "trouvé"]);
    // Neither Escape nor time takes them away.
    cx.simulate_keystrokes("escape");
    cx.executor().advance_clock(Duration::from_secs(20));
    assert_eq!(said(&shell, cx).len(), 2);
    first.send(()).unwrap();
    settle(cx);
    cx.executor().advance_clock(Duration::from_millis(150));
    let now = said(&shell, cx);
    assert!(now.contains(&"fini".to_string()) && now.contains(&"Export : 40 sur 214".to_string()), "{now:?}");
    // « Arrêter »: said at once, over once the job has seen it.
    click("toast-stop", cx);
    assert!(said(&shell, cx).contains(&"Export : arrêt après cette note".to_string()));
    second.send(()).unwrap();
    let now = said(&shell, cx);
    assert!(now.iter().any(|text| text.starts_with("arrêté")) && now.len() == 2, "{now:?}");
}

/// Eight may wait; the ninth is refused and says so. One stopped before its turn never begins.
#[gpui::test]
fn too_many_jobs_are_refused(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "jobs-many");
    let mut ends: Vec<_> = (0..9).map(|_| job(&shell, "Travail", cx)).collect();
    assert!(ends.iter().all(|(began, _)| *began));
    assert!(!job(&shell, "De trop", cx).0);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "Trop de travaux")));
    let last = shell.read_with(cx, |s, _| s.toasts.iter().filter_map(|t| t.job).next_back()).unwrap();
    shell.update_in(cx, |s, window, cx| s.stop_job(last, window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "arrêté")));
    ends.pop();
    for (_, end) in ends {
        end.send(()).unwrap();
        settle(cx);
    }
    assert!(shell.read_with(cx, |s, _| s.toasts.iter().all(|t| t.job.is_none())));
}

/// Another vault is opened: what the job came to is told to nobody, and its message goes.
#[gpui::test]
fn a_job_ends_with_its_vault(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "jobs-vault");
    let (_, end) = job(&shell, "Import", cx);
    let other = root.join("Autre");
    fs::create_dir(&other).unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(other, window, cx));
    settle(cx);
    end.send(()).ok();
    assert!(said(&shell, cx).iter().all(|text| text != "fini" && !text.starts_with("Import")));
}

/// A note typed in while the library gives it another name stays one note, with all that was typed.
#[gpui::test]
fn a_note_typed_in_while_it_is_renamed_stays_one(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "jobs-rename");
    write(&root, "References/vieux.md", "---\ncitekey: vieux\n---\nTexte\n");
    watch(cx);
    let note = root.join("References/vieux.md");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note, window, cx));
    settle(cx);
    let (renamed, wait) = oneshot::channel::<()>();
    let (go, done) = oneshot::channel::<()>();
    shell.update_in(cx, |s, window, cx| {
        assert!(s.ready_for_library(None, cx));
        s.start_job(
            "Clé",
            window,
            cx,
            |shelf, _| {
                Box::pin(async move {
                    let inputs =
                        KeyInputs { title: "Le port".into(), family_names: vec!["Quist".into()], year: Some(2020) };
                    let from = VaultPath::new("References/vieux.md").unwrap();
                    let turn = shelf.library.exclusive().await?;
                    let key = turn.make_citekey(&inputs, None)?;
                    let to = VaultPath::new(&format!("References/{key}.md")).unwrap();
                    turn.vault().rename(&from, &to)?;
                    renamed.send(()).ok();
                    done.await.ok();
                    Ok(())
                })
            },
            |_, _: Result<(), _>, _, _| None,
        );
    });
    settle(cx);
    drop(wait);
    assert!(!note.exists());
    // Typed after the file moved, before the window knows: the save goes to the new name.
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("Tapé");
    cx.executor().advance_clock(SAVED);
    settle(cx);
    assert!(!note.exists(), "the old file is not made again");
    // Unless another note took the old name: it is that one's own.
    let moved = |cx: &mut Cx| shell.read_with(cx, |s, _| s.whereabouts(&note));
    assert_ne!(moved(cx), note);
    fs::write(&note, "Autre").unwrap();
    assert_eq!(moved(cx), note);
    fs::remove_file(&note).unwrap();
    go.send(()).unwrap();
    settle(cx);
    watch(cx);
    let files = files(&root.join("References"));
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(fs::read_to_string(&files[0]).unwrap().contains("Tapé"));
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(files[0].clone()));
}

/// Nothing begins on a note whose text could not be saved.
#[cfg(unix)]
#[gpui::test]
fn the_library_waits_for_what_is_typed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "jobs-unsaved");
    write(&root, "References/a.md", "Texte\n");
    watch(cx);
    let note = root.join("References/a.md");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note, window, cx));
    settle(cx);
    cx.simulate_input("Tapé ");
    let own = [VaultPath::new("References/a.md").unwrap()];
    assert!(shell.update(cx, |s, cx| s.ready_for_library(Some(&own), cx)));
    assert!(fs::read_to_string(&note).unwrap().contains("Tapé"));
    // Its place is taken by a folder: no save goes through.
    fs::remove_file(&note).unwrap();
    fs::create_dir(&note).unwrap();
    cx.simulate_input("encore ");
    assert!(!shell.update(cx, |s, cx| s.ready_for_library(Some(&own), cx)));
    let elsewhere = [VaultPath::new("References/b.md").unwrap()];
    assert!(shell.update(cx, |s, cx| s.ready_for_library(Some(&elsewhere), cx)));
}
