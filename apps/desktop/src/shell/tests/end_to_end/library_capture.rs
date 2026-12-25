//! A source comes into the library: by its DOI, twice, with no answer, and by hand.

use super::super::library::{ask, click, crossref, until};
use super::*;
use crate::views::library::{add::Add, dialog::Step, new_reference::NewReference};

const NOTE: &str = "References/quistQuietHarbours2020.md";

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let Journey { shell, root } = j;
    let server = crossref();
    ask(shell, &server, cx);
    let step = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.dialog_of::<Add>().map(|add| add.read(cx).step.clone()))
    };
    let path = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().path.clone());

    // The identifier in the clipboard is there, ready to be looked up; Enter looks, Enter files.
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("https://doi.org/10.5555/QUIET ".into())));
    cx.simulate_keystrokes("secondary-shift-a");
    settle(cx);
    assert_eq!(
        shell.read_with(cx, |s, cx| s.dialog_of::<Add>().unwrap().read(cx).text(cx)),
        "https://doi.org/10.5555/QUIET"
    );
    assert!(cx.debug_bounds("add-step-0-done").is_some() && cx.debug_bounds("add-step-1-left").is_some());
    cx.simulate_keystrokes("enter");
    until("the answer", cx, |cx| step(cx) == Some(Step::Ready));
    assert!(cx.debug_bounds("add-found").is_some() && cx.debug_bounds("add-step-2-done").is_some());
    assert!(!root.join(NOTE).exists(), "nothing is written before it is asked");
    cx.simulate_keystrokes("enter");
    until("the note", cx, |cx| path(cx) == Some(root.join(NOTE)));
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
    let text = j.text(cx);
    for line in ["citekey: quistQuietHarbours2020", "doi: 10.5555/quiet", "status: queued", "[[Ada Quist]]"] {
        assert!(text.contains(line), "{line} in {text}");
    }
    assert_eq!(fs::read_to_string(root.join(NOTE)).unwrap(), text);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "quistQuietHarbours2020 (Crossref)")));
    assert!(shell.read_with(cx, |s, _| s.notes.iter().any(|note| note.path == root.join(NOTE))), "listed at once");

    // The same one again: the library has it, and nobody is asked.
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    let asked = server.asked().len();
    cx.simulate_keystrokes("secondary-shift-a enter");
    until("the note it has", cx, |cx| step(cx) == Some(Step::Ready));
    assert_eq!(server.asked().len(), asked);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(path(cx), Some(root.join(NOTE)));
    assert_eq!(fs::read_dir(root.join("References")).unwrap().count(), 1);

    // Escape while it looks: nothing is written, and the keys are back in the note.
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("rien d'utile".into())));
    cx.simulate_keystrokes("secondary-shift-a");
    cx.simulate_input("10.5555/slow");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(matches!(step(cx), Some(Step::Loading(_))) && cx.debug_bounds("dialog-step").is_some());
    // The keys of the page do nothing under the dialog.
    cx.simulate_keystrokes("secondary-p secondary-n");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.palette.is_none() && s.dialog.is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
    assert_eq!(path(cx), Some(root.join(NOTE)), "no new note was begun either");
    assert!(shell.update_in(cx, |s, window, cx| s.pane().editor.focus_handle(cx).is_focused(window)));
    assert_eq!(fs::read_dir(root.join("References")).unwrap().count(), 1);

    // Nobody knows it: said in the dialog, and the identifier is kept for the source entered by hand.
    cx.simulate_keystrokes("secondary-shift-a");
    cx.simulate_input("10.5555/unknown");
    cx.simulate_keystrokes("enter");
    until("no answer", cx, |cx| matches!(step(cx), Some(Step::Failed(_))));
    let Some(Step::Failed(why)) = step(cx) else { unreachable!() };
    assert!(why.contains("10.5555/unknown") && why.contains("à la main"), "{why}");
    assert!(cx.debug_bounds("dialog-error").is_some());
    click("dialog-by-hand", cx);
    let form = shell.read_with(cx, |s, _| s.dialog_of::<NewReference>()).expect("the form");
    // Without a title it says so, and what is typed stays.
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(matches!(form.read_with(cx, |form, _| form.step.clone()), Step::Failed(why) if why.contains("titre")));
    cx.simulate_input("Ports oubliés");
    // Tab goes through the kinds of source, then the fields: the title, the authors.
    cx.simulate_keystrokes("tab");
    cx.simulate_input("Ada Quist");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Moreau, Luc");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("1998");
    cx.simulate_keystrokes("secondary-enter");
    let made = root.join("References/quistPortsOublies1998.md");
    until("the note by hand", cx, |cx| path(cx) == Some(made.clone()));
    let text = fs::read_to_string(&made).unwrap();
    for line in ["type: book", "[[Ada Quist]]", "[[Luc Moreau]]", "year: 1998", "doi: 10.5555/unknown"] {
        assert!(text.contains(line), "{line} in {text}");
    }
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));

    // « Annuler » puts it in the trash; one written in since stays.
    click("toast-undo", cx);
    assert!(!made.exists() && root.join(".trash/quistPortsOublies1998.md").is_file());
    let note = root.join(NOTE);
    shell.update(cx, |s, cx| s.trash_new(&note, "un autre texte", cx));
    assert!(note.exists() && shell.read_with(cx, |s, _| s.told(Tone::Info, "laissée telle quelle")));

    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    settle(cx);
}
