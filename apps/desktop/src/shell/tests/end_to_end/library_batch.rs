//! A folder of references gets a status after a preview; one of them cannot be written, and is named; undone, every
//! byte is back. Cancel writes nothing.

use super::super::library::{Cx, click, command, message, settings, until};
use super::*;
use crate::views::library::batch::Batch;

const NOTES: [(&str, &str); 4] = [
    ("References/mer/vendel1998.md", "---\ncitekey: vendel1998\ntitle: Le Large\nstatus: queued   # à lire\n---\n"),
    ("References/mer/quist2020.md", "---\ncitekey: quist2020\ntitle: Port calme\n---\nTexte.\n"),
    ("References/mer/ong1982.md", "---\ncitekey: ong1982\ntitle: Orality\nstatus: reading\n---\n"),
    ("References/loin.md", "---\ncitekey: loin\ntitle: Loin\n---\n"),
];

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    settings(root, "{}", cx);
    for (file, text) in NOTES {
        fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        fs::write(root.join(file), text).unwrap();
    }
    j.settle(cx);
    let unchanged = || NOTES.iter().all(|(file, text)| fs::read_to_string(root.join(file)).unwrap() == *text);
    let preview = |cx: &mut Cx| {
        let view = shell.read_with(cx, |s, _| s.dialog_of::<Batch>()).expect("the dialog");
        until("the preview", cx, |cx| view.read_with(cx, |v, _| v.shown().is_some()));
        view.read_with(cx, |v, _| {
            let plan = v.shown().unwrap();
            let names = |note: &store::VaultPath| note.stem().to_string();
            (v.labels(), plan.todo().map(names).collect::<Vec<_>>(), plan.skipped().count())
        })
    };

    // From the menu of the folder: this folder only. Cancelled, nothing is written.
    let menu = |cx: &mut Cx| {
        let folder = [root.join("References/mer")];
        shell.update_in(cx, |s, window, cx| {
            let entries = s.library_entries(&folder);
            let (_, what) = entries[0];
            s.library_menu(what, &folder, window, cx);
        });
        settle(cx);
    };
    menu(cx);
    let (labels, todo, skipped) = preview(cx);
    assert_eq!(labels[0], "Références de References/mer");
    assert_eq!((todo.len(), skipped), (2, 1), "vendel1998 is queued, the first status: {todo:?}");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()) && unchanged());

    menu(cx);
    preview(cx);
    click("batch-status-1", cx);
    let (_, todo, skipped) = preview(cx);
    assert_eq!((todo.len(), skipped), (2, 1), "ong1982 is being read already: {todo:?}");
    // It goes between the preview and the work: it is named, and the others are done.
    fs::remove_file(root.join("References/mer/quist2020.md")).unwrap();
    cx.simulate_keystrokes("enter");
    message(shell, Tone::Failed, "1 modifié(s), 1 en échec", cx);
    let done = fs::read_to_string(root.join(NOTES[0].0)).unwrap();
    assert_eq!(done, NOTES[0].1.replace("queued ", "reading "), "the rest of the line stays");
    assert!(shell.read_with(cx, |s, _| s.dialog.is_some()), "the report names it");
    cx.simulate_keystrokes("escape");
    fs::write(root.join(NOTES[1].0), NOTES[1].1).unwrap();
    j.settle(cx);
    click("toast-undo", cx);
    message(shell, Tone::Done, "Annulé : 1 comme avant", cx);
    assert!(unchanged());

    // The command reaches all of them.
    command("modifier des références par lot", cx);
    let (labels, _, _) = preview(cx);
    assert_eq!(labels.last().unwrap(), "Toutes les références de References");
    cx.simulate_keystrokes("escape");
    fs::remove_dir_all(root.join("References")).unwrap();
    fs::remove_file(root.join(::library::settings::SETTINGS_PATH)).unwrap();
    j.settle(cx);
}
