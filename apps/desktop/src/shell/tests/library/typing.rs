//! Notes open and typed in, or changed by another program, while the library works on them.

use super::undo::hold;
use super::*;
use crate::views::library::{batch::Batch, choose::Choose};
use ::library::{batch::BatchAction, duplicates::DuplicateGroup};
use library_batch::Aim;
use store::VaultPath;

fn at(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is gone"))
}

/// The notes of the vault, by their name.
fn notes(root: &Path) -> Vec<String> {
    let all = files(root).into_iter().map(|file| file.strip_prefix(root).unwrap().to_string_lossy().into_owned());
    let mut all: Vec<_> = all.filter(|file| file.ends_with(".md") && !file.starts_with('.')).collect();
    all.sort();
    all
}

fn open(shell: &Entity<Shell>, path: PathBuf, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| s.open(&path, window, cx));
    settle(cx);
}

/// Goes on typing at the end of the note in sight.
fn type_in(text: &str, cx: &mut Cx) {
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input(text);
}

fn idle(shell: &Entity<Shell>, cx: &mut Cx) {
    until("the end", cx, |cx| shell.read_with(cx, |s, _| !s.library_may_rename()));
    cx.executor().advance_clock(SAVED);
    settle(cx);
    watch(cx);
}

/// Two panes: the reference that gets another name, and a note that links to it. Both are typed in while the job waits
/// for its turn, and after it began.
#[gpui::test]
fn two_panes_typed_in_while_a_citekey_is_made(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-key");
    write(&root, "References/un.md", "---\ncitekey: un\nauthors: [Ada Quist]\nyear: 2020\n---\nLu.\n");
    write(&root, "Climat.md", "Voir [[un]] et [[un|elle]].\n\nFin.\n");
    watch(cx);
    open(&shell, root.join("References/un.md"), cx);
    shell.update_in(cx, |s, window, cx| s.split(logic::layout::Side::Right, window, cx));
    settle(cx);
    open(&shell, root.join("Climat.md"), cx);
    assert_eq!(shell.read_with(cx, |s, _| s.panes.len()), 2);
    let held = hold(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.new_citekey(at("References/un.md"), window, cx));
    type_in("Ici", cx);
    shell.update_in(cx, |s, window, cx| {
        let other = 1 - s.active;
        s.focus_pane(other, window, cx);
    });
    settle(cx);
    type_in("Là", cx);
    held.send(()).unwrap();
    settle(cx);
    type_in(" aussi", cx);
    idle(&shell, cx);
    assert_eq!(notes(&root), ["Climat.md", "References/quist2020.md"]);
    let all = read(&root, "Climat.md") + &read(&root, "References/quist2020.md");
    assert!(all.contains("Voir [[quist2020]] et [[quist2020|elle]]."), "{all}");
    assert!(
        ["Ici", "Là aussi", "citekey: quist2020", "Lu.\n", "Fin.\n"].iter().all(|part| all.contains(part)),
        "{all}"
    );
    for pane in 0..2 {
        let (text, path) =
            shell.read_with(cx, |s, cx| (s.panes[pane].editor.read(cx).text().to_string(), s.panes[pane].path.clone()));
        assert_eq!(text, fs::read_to_string(path.unwrap()).unwrap());
    }
}

/// The preview is of a moment: what changed since is taken as it is now, and what is gone is named.
#[gpui::test]
fn a_batch_takes_the_notes_as_they_are_now(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-batch");
    for name in ["un", "deux", "trois"] {
        write(&root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\nstatus: queued\n---\nA.\n"));
    }
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.batch_edit(Aim::Here(None), None, window, cx));
    settle(cx);
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Batch>()).unwrap();
    click("batch-status-1", cx);
    until("the preview", cx, |cx| view.read_with(cx, |v, _| v.shown().is_some_and(|plan| plan.todo().count() == 3)));
    // Before the app sees any of it.
    write(&root, "References/un.md", "---\r\ncitekey: un\r\nstatus: queued # à lire\r\nplus: 1\r\n---\r\nB.  \r\n");
    fs::remove_file(root.join("References/deux.md")).unwrap();
    cx.simulate_keystrokes("enter");
    until("a report", cx, |cx| cx.debug_bounds("dialog-report").is_some());
    let text = read(&root, "References/un.md");
    assert!(text.contains("status: reading") && text.contains("plus: 1\r\n") && text.ends_with("B.  \r\n"), "{text:?}");
    assert_eq!(notes(&root), ["References/trois.md", "References/un.md"], "what was deleted is not made again");
}

/// Changed by another program between the lookup and the answer: that value stays.
#[gpui::test]
fn a_refresh_leaves_what_changed_since(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-refresh");
    let server = crossref();
    ask(&shell, &server, cx);
    write(&root, "References/un.md", "---\ncitekey: un\ntitle: Ports\ndoi: 10.5555/quiet\n---\n");
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.refresh_note(at("References/un.md"), window, cx));
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Choose>()).unwrap();
    until("the differences", cx, |cx| cx.debug_bounds("choose-0").is_some());
    let own = "---\ncitekey: un\ntitle: Ports\ndoi: 10.5555/quiet\njournal: Le mien\n---\nMoi.\n";
    write(&root, "References/un.md", own);
    drop(view);
    cx.simulate_keystrokes("enter");
    settle(cx);
    idle(&shell, cx);
    let text = read(&root, "References/un.md");
    assert!(text.contains("journal: Le mien") && !text.contains("Journal of Tides"), "{text}");
    assert!(text.ends_with("Moi.\n"));
}

/// The note that goes is open and typed in: it is saved first, and nothing of it is lost.
#[gpui::test]
fn a_merge_keeps_what_is_typed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-merge");
    write(&root, ".obsidian/app.json", "{}");
    write(&root, ".obsidian/plugins/stacks/data.json", "{}");
    write(&root, "References/un.md", "---\ncitekey: un\ntitle: T1\n---\nPremier.\n");
    write(&root, "References/deux.md", "---\ncitekey: autre\ntitle: T\n---\nSecond.\n");
    write(&root, "Climat.md", "[[deux]]\n");
    watch(cx);
    open(&shell, root.join("References/deux.md"), cx);
    type_in("Tapé.", cx);
    let group = DuplicateGroup { paths: vec![at("References/deux.md"), at("References/un.md")], pairs: Vec::new() };
    shell.update_in(cx, |s, window, cx| s.merge_group(group, false, window, cx));
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "fusionnée", cx);
    idle(&shell, cx);
    assert_eq!(notes(&root), ["Climat.md", "References/un.md"]);
    let text = read(&root, "References/un.md");
    assert!(["Premier.", "Second.", "Tapé."].iter().all(|part| text.contains(part)), "{text}");
    // Typed in the one that stays, then taken back: it stays, and the other comes back beside it.
    type_in("Après.", cx);
    click("toast-undo", cx);
    until("a report", cx, |cx| cx.debug_bounds("dialog-report").is_some());
    let text = read(&root, "References/un.md");
    assert!(text.contains("Après.") && read(&root, "References/deux.md").contains("Tapé."), "{text}");
    let obsidian = files(&root.join(".obsidian")).into_iter().map(|f| fs::read_to_string(f).unwrap());
    assert_eq!(obsidian.collect::<Vec<_>>(), ["{}", "{}"]);
}

/// A note that cannot be written is named, the others are done, and undo leaves it alone.
#[cfg(unix)]
#[gpui::test]
fn a_note_that_cannot_be_written_is_named(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-readonly");
    for name in ["un", "deux"] {
        write(&root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\nstatus: queued\n---\nA.\n"));
    }
    watch(cx);
    // Its text is no UTF-8 by now: it can be neither read nor written.
    let bytes = b"---\ncitekey: deux\nstatus: queued\n---\n\xff\xfe\n";
    fs::write(root.join("References/deux.md"), bytes).unwrap();
    let both = vec![at("References/un.md"), at("References/deux.md")];
    shell.update_in(cx, |s, window, cx| s.run_batch(both, BatchAction::Status("reading".into()), window, cx));
    until("a report", cx, |cx| cx.debug_bounds("dialog-report").is_some());
    assert!(read(&root, "References/un.md").contains("status: reading"));
    assert_eq!(fs::read(root.join("References/deux.md")).unwrap(), bytes);
    cx.simulate_keystrokes("escape");
    click("toast-undo", cx);
    message(&shell, Tone::Done, "Annulé : 1", cx);
    assert!(read(&root, "References/un.md").contains("status: queued"));
    assert_eq!(fs::read(root.join("References/deux.md")).unwrap(), bytes);
}
