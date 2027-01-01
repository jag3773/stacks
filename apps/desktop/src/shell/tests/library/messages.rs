use super::undo::hold;
use super::*;
use crate::views::library::report::ReportView;
use ::library::library::Kept;
use library_jobs::Finished;

fn offered(shell: &Entity<Shell>, cx: &mut Cx) -> bool {
    settle(cx);
    shell.read_with(cx, |s, _| s.toasts.iter().any(|toast| toast.undo.is_some()))
}

#[gpui::test]
fn the_way_back_of_work_half_done_stays(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-half");
    write(&root, "Note.md", "# Note\n");
    watch(cx);
    shell.update(cx, |s, cx| {
        s.say(Tone::Failed, "a failure", cx);
        s.say_with(Tone::Failed, "halfway", Some(Undo::Library(Kept::default())), cx);
    });
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Note.md"), window, cx));
    settle(cx);
    cx.simulate_input("Typed");
    cx.executor().advance_clock(SAVED);
    cx.simulate_keystrokes("escape");
    assert!(offered(&shell, cx));
    assert!(!shell.read_with(cx, |s, _| s.told(Tone::Failed, "a failure")), "a plain failure goes");
    cx.executor().advance_clock(Duration::from_secs(61));
    assert!(!offered(&shell, cx));
}

#[gpui::test]
fn a_message_with_something_to_do_stays_a_minute(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-minute");
    let new = Undo::TrashNew(root.join("a.md"), String::new());
    shell.update(cx, |s, cx| {
        s.say(Tone::Info, "nothing to do", cx);
        s.say_with(Tone::Done, "imported", Some(Undo::Import), cx);
        s.say_with(Tone::Done, "added", Some(new), cx);
        s.say_offering(Tone::Info, "messages", Offer::ShowMessages, cx);
    });
    let said = |cx: &mut Cx| {
        settle(cx);
        shell.read_with(cx, |s, _| s.toasts.iter().map(|toast| toast.text.clone()).collect::<Vec<_>>())
    };
    cx.executor().advance_clock(Duration::from_secs(50));
    assert_eq!(said(cx), ["imported", "added", "messages"]);
    cx.executor().advance_clock(Duration::from_secs(11));
    assert!(said(cx).is_empty());
}

#[gpui::test]
fn the_command_answers_what_was_said_last(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-latest");
    ["a", "b", "c"].iter().for_each(|name| write(&root, &format!(".trash/{name}.md"), name));
    let undo = |name: &str| {
        let name = format!("{name}.md");
        Some(Undo::PutBack(root.join(".trash").join(&name), root.join(name)))
    };
    let back = || ["a", "b", "c"].map(|name| root.join(format!("{name}.md")).exists());
    shell.update(cx, |s, cx| {
        s.say_with(Tone::Failed, "halfway", undo("a"), cx);
        s.say_with(Tone::Done, "done", undo("b"), cx);
        s.say_with(Tone::Failed, "halfway", undo("c"), cx);
    });
    let said = shell.read_with(cx, |s, _| s.toasts.iter().map(|toast| toast.text.clone()).collect::<Vec<_>>());
    assert_eq!(said, ["halfway", "done"], "the places are the same");
    command("do what the last message offers", cx);
    assert_eq!(back(), [false, false, true]);
    command("do what the last message offers", cx);
    assert_eq!(back(), [false, true, true]);
}

#[gpui::test]
fn the_command_takes_the_offer_made_again(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "messages-offer");
    shell.update(cx, |s, cx| {
        s.say_offering(Tone::Failed, "messages", Offer::ShowMessages, cx);
        s.say_with(Tone::Done, "imported", Some(Undo::Import), cx);
        s.say_offering(Tone::Failed, "messages", Offer::ShowMessages, cx);
    });
    command("do what the last message offers", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<ReportView>().is_some()));
    assert!(offered(&shell, cx), "the import can still be undone");
}

#[gpui::test]
fn a_job_that_goes_to_its_end_is_not_stopped(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "messages-stop");
    let (send, end) = futures::channel::oneshot::channel::<()>();
    let held = hold(&shell, cx);
    shell.update_in(cx, |s, window, cx| {
        s.start_whole_job(
            "Merge",
            window,
            cx,
            |_| {
                Box::pin(async move {
                    end.await.ok();
                    Ok(())
                })
            },
            |_, _, _, _| Some(Finished::said(Tone::Done, "finished")),
        );
    });
    settle(cx);
    let last = |cx: &mut Cx| {
        let id = shell.read_with(cx, |s, _| s.toasts.last().unwrap().id);
        shell.read_with(cx, |s, _| s.library.jobs.can_stop(id))
    };
    assert!(last(cx), "it waits for its turn");
    held.send(()).unwrap();
    settle(cx);
    assert!(!last(cx));
    assert!(cx.debug_bounds("toast-stop").is_none());
    send.send(()).unwrap();
    message(&shell, Tone::Done, "finished", cx);
}

#[gpui::test]
fn a_job_stopped_before_its_turn_is_no_failure(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-cancel");
    write(&root, "References/a.md", "---\ncitekey: a\ndoi: 10.5555/quiet\n---\n");
    write(&root, "Inbox/clip.md", "Read.\n");
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("References/a.md"), window, cx));
    let _held = hold(&shell, cx);
    let jobs: [fn(&mut Shell, &mut Window, &mut Context<Shell>); 6] = [
        Shell::complete_note,
        Shell::extract_note,
        Shell::send_to_tablet,
        Shell::check_tablet,
        Shell::process_inbox,
        Shell::undo_import,
    ];
    for (nth, job) in jobs.into_iter().enumerate() {
        shell.update_in(cx, job);
        settle(cx);
        let id = shell.read_with(cx, |s, _| s.toasts.last().unwrap().job).unwrap_or_else(|| panic!("job {nth}"));
        shell.update_in(cx, |s, window, cx| s.stop_job(id, window, cx));
        settle(cx);
        assert!(!shell.read_with(cx, |s, _| s.told(Tone::Failed, "")), "job {nth}");
    }
    let undo = shell.read_with(cx, |s, _| s.toasts.last().unwrap().undo.clone());
    assert_eq!(undo, Some(Undo::Import));
}

#[gpui::test]
fn a_message_leaves_the_formatting_bar_alone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-bar");
    write(&root, "Note.md", "# Note\n");
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Note.md"), window, cx));
    let long = "A message that is long enough to reach the middle of the window, where the buttons of the note are";
    shell.update(cx, |s, cx| s.say_with(Tone::Done, long, Some(Undo::Import), cx));
    let id = shell.read_with(cx, |s, _| s.toasts.last().unwrap().id);
    let card: &'static str = format!("toast-card-{id}").leak();
    for (width, open) in [(900., false), (420., false), (420., true)] {
        cx.simulate_resize(size(px(width), px(600.)));
        settle(cx);
        if open {
            click("format-toggle", cx);
        }
        let card = cx.debug_bounds(card).unwrap();
        let bars: Vec<_> = ["format-bar", "format-toggle"].iter().filter_map(|id| cx.debug_bounds(id)).collect();
        assert_eq!(bars.len(), if open { 2 } else { 1 });
        assert!(bars.iter().all(|bar| card.bottom() <= bar.top()), "{width} {open}: {card:?} over {bars:?}");
        assert!(card.top() > px(0.) && card.left() > px(0.), "{width}: {card:?}");
    }
}

#[gpui::test]
fn a_message_leaves_the_bar_of_a_selection_alone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-list");
    write(&root, "References/one.md", "---\ncitekey: one\ntitle: One\n---\n");
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.create_library_list(window, cx));
    until("the list", cx, |cx| shell.read_with(cx, |s, _| s.pane().list_view().is_some()));
    cx.simulate_keystrokes("space");
    until("the bar", cx, |cx| cx.debug_bounds("base-bar").is_some());
    shell.update(cx, |s, cx| s.say_with(Tone::Done, "unread ".repeat(20), Some(Undo::Import), cx));
    let id = shell.read_with(cx, |s, _| s.toasts.last().unwrap().id);
    let mut lines = Vec::new();
    for (width, scale) in [(1000., 0.), (420., 0.), (360., 0.), (1000., 6.)] {
        cx.simulate_resize(size(px(width), px(700.)));
        shell.update_in(cx, |s, window, cx| s.resize_text(Some(scale), window, cx));
        settle(cx);
        let card = cx.debug_bounds(format!("toast-card-{id}").leak()).unwrap();
        let bar = cx.debug_bounds("base-bar").unwrap();
        assert!(card.bottom() <= bar.top(), "{width} {scale}: {card:?} over {bar:?}");
        assert!(card.bottom() > bar.top() - px(80.), "{width} {scale}: {card:?} far above {bar:?}");
        lines.push(bar.size.height);
    }
    assert!(lines[1] > lines[0] * 2., "the bar takes several lines in a narrow window: {lines:?}");
}

#[gpui::test]
fn a_check_that_has_much_to_say_shows_it(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "messages-tablet");
    let told = |n: usize| (0..n).map(|n| (Tone::Info, format!("a{n}.pdf came back"), None)).collect::<Vec<_>>();
    shell.update_in(cx, |s, window, cx| s.tablet_checked(told(3), window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none() && s.told(Tone::Info, "a2.pdf")));
    shell.update_in(cx, |s, window, cx| s.tablet_checked(told(5), window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<ReportView>().is_some()));
    click("dialog-copy", cx);
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())).unwrap();
    assert!(copied.starts_with("# Tablet folder") && copied.contains("a4.pdf"), "{copied}");
}

#[gpui::test]
fn a_tablet_folder_in_the_vault_is_refused(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-folder");
    fs::create_dir(root.join("Tablet")).unwrap();
    let row = library_settings::LibraryRow::named("tablet-folder").unwrap();
    shell.update_in(cx, |s, window, cx| s.take_library_folder(row, &root.join("Tablet"), window, cx));
    message(&shell, Tone::Failed, "This folder is in the vault", cx);
    assert_eq!(set(&shell, cx).tablet_folder, "");
    let typed = root.join("Tablet").display().to_string();
    assert!(shell.read_with(cx, |s, _| s.check_setting(row, &typed)).is_err());
    assert!(shell.read_with(cx, |s, _| s.check_setting(row, "")).is_ok());
    let outside = std::env::temp_dir();
    shell.update_in(cx, |s, window, cx| s.take_library_folder(row, &outside, window, cx));
    until("saved", cx, |cx| set(&shell, cx).tablet_folder == outside.display().to_string());
}

#[gpui::test]
fn a_health_check_that_failed_is_tried_again(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "messages-health");
    settings(&root, r#"{"referencesFolder": "../outside"}"#, cx);
    shell.update_in(cx, |s, window, cx| s.open_library_health(window, cx));
    until("the fault", cx, |cx| cx.debug_bounds("library-health-again").is_some());
    click("library-health-again", cx);
    until("the fault again", cx, |cx| cx.debug_bounds("library-health-again").is_some());
    settings(&root, "{}", cx);
    until("nothing to fix", cx, |cx| cx.debug_bounds("library-health-empty").is_some());
    assert!(cx.debug_bounds("library-health-again").is_none());
}
