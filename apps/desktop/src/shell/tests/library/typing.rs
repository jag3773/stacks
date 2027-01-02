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

#[gpui::test]
fn two_panes_typed_in_while_a_citekey_is_made(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-key");
    write(&root, "References/one.md", "---\ncitekey: one\nauthors: [Ada Quist]\nyear: 2020\n---\nRead.\n");
    write(&root, "Climate.md", "See [[one]] and [[one|her]].\n\nEnd.\n");
    watch(cx);
    open(&shell, root.join("References/one.md"), cx);
    shell.update_in(cx, |s, window, cx| s.split(logic::layout::Side::Right, window, cx));
    settle(cx);
    open(&shell, root.join("Climate.md"), cx);
    assert_eq!(shell.read_with(cx, |s, _| s.panes.len()), 2);
    let held = hold(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.new_citekey(at("References/one.md"), window, cx));
    type_in("Here", cx);
    shell.update_in(cx, |s, window, cx| {
        let other = 1 - s.active;
        s.focus_pane(other, window, cx);
    });
    settle(cx);
    type_in("There", cx);
    held.send(()).unwrap();
    settle(cx);
    type_in(" too", cx);
    idle(&shell, cx);
    assert_eq!(notes(&root), ["Climate.md", "References/quistOne2020.md"]);
    let all = read(&root, "Climate.md") + &read(&root, "References/quistOne2020.md");
    assert!(all.contains("See [[quistOne2020]] and [[quistOne2020|her]]."), "{all}");
    assert!(
        ["Here", "There too", "citekey: quistOne2020", "Read.\n", "End.\n"].iter().all(|part| all.contains(part)),
        "{all}"
    );
    for pane in 0..2 {
        let (text, path) =
            shell.read_with(cx, |s, cx| (s.panes[pane].editor.read(cx).text().to_string(), s.panes[pane].path.clone()));
        assert_eq!(text, fs::read_to_string(path.unwrap()).unwrap());
    }
}

#[gpui::test]
fn a_batch_takes_the_notes_as_they_are_now(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-batch");
    for name in ["one", "two", "three"] {
        write(&root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\nstatus: queued\n---\nA.\n"));
    }
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.batch_edit(Aim::Here(None), None, window, cx));
    settle(cx);
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Batch>()).unwrap();
    click("batch-status-1", cx);
    until("the preview", cx, |cx| view.read_with(cx, |v, _| v.shown().is_some_and(|plan| plan.todo().count() == 3)));
    write(&root, "References/one.md", "---\r\ncitekey: one\r\nstatus: queued # to read\r\nplus: 1\r\n---\r\nB.  \r\n");
    fs::remove_file(root.join("References/two.md")).unwrap();
    cx.simulate_keystrokes("enter");
    until("a report", cx, |cx| cx.debug_bounds("dialog-report").is_some());
    let text = read(&root, "References/one.md");
    assert!(text.contains("status: reading") && text.contains("plus: 1\r\n") && text.ends_with("B.  \r\n"), "{text:?}");
    assert_eq!(notes(&root), ["References/one.md", "References/three.md"], "what was deleted is not made again");
}

#[gpui::test]
fn a_refresh_leaves_what_changed_since(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-refresh");
    let server = crossref();
    ask(&shell, &server, cx);
    write(&root, "References/one.md", "---\ncitekey: one\ntitle: Ports\ndoi: 10.5555/quiet\n---\n");
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.refresh_note(at("References/one.md"), window, cx));
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Choose>()).unwrap();
    until("the differences", cx, |cx| cx.debug_bounds("choose-0").is_some());
    let own = "---\ncitekey: one\ntitle: Ports\ndoi: 10.5555/quiet\njournal: My own\n---\nMine.\n";
    write(&root, "References/one.md", own);
    drop(view);
    cx.simulate_keystrokes("enter");
    settle(cx);
    idle(&shell, cx);
    let text = read(&root, "References/one.md");
    assert!(text.contains("journal: My own") && !text.contains("Journal of Tides"), "{text}");
    assert!(text.ends_with("Mine.\n"));
}

#[gpui::test]
fn a_merge_keeps_what_is_typed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-merge");
    write(&root, ".obsidian/app.json", "{}");
    write(&root, ".obsidian/plugins/stacks/data.json", "{}");
    write(&root, "References/one.md", "---\ncitekey: one\ntitle: T1\n---\nFirst.\n");
    write(&root, "References/two.md", "---\ncitekey: other\ntitle: T\n---\nSecond.\n");
    write(&root, "Climate.md", "[[two]]\n");
    watch(cx);
    open(&shell, root.join("References/two.md"), cx);
    type_in("Typed.", cx);
    let group = DuplicateGroup { paths: vec![at("References/two.md"), at("References/one.md")], pairs: Vec::new() };
    shell.update_in(cx, |s, window, cx| s.merge_group(group, false, window, cx));
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Merged", cx);
    idle(&shell, cx);
    assert_eq!(notes(&root), ["Climate.md", "References/one.md"]);
    let text = read(&root, "References/one.md");
    assert!(["First.", "Second.", "Typed."].iter().all(|part| text.contains(part)), "{text}");
    type_in("After.", cx);
    click("toast-undo", cx);
    until("a report", cx, |cx| cx.debug_bounds("dialog-report").is_some());
    let text = read(&root, "References/one.md");
    assert!(text.contains("After.") && read(&root, "References/two.md").contains("Typed."), "{text}");
    let obsidian = files(&root.join(".obsidian")).into_iter().map(|f| fs::read_to_string(f).unwrap());
    assert_eq!(obsidian.collect::<Vec<_>>(), ["{}", "{}"]);
}

#[cfg(unix)]
#[gpui::test]
fn a_note_that_cannot_be_written_is_named(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "typing-readonly");
    for name in ["one", "two"] {
        write(&root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\nstatus: queued\n---\nA.\n"));
    }
    watch(cx);
    let bytes = b"---\ncitekey: two\nstatus: queued\n---\n\xff\xfe\n";
    fs::write(root.join("References/two.md"), bytes).unwrap();
    let both = vec![at("References/one.md"), at("References/two.md")];
    shell.update_in(cx, |s, window, cx| s.run_batch(both, BatchAction::Status("reading".into()), window, cx));
    until("a report", cx, |cx| cx.debug_bounds("dialog-report").is_some());
    assert!(read(&root, "References/one.md").contains("status: reading"));
    assert_eq!(fs::read(root.join("References/two.md")).unwrap(), bytes);
    cx.simulate_keystrokes("escape");
    click("toast-undo", cx);
    message(&shell, Tone::Done, "Undone: 1", cx);
    assert!(read(&root, "References/one.md").contains("status: queued"));
    assert_eq!(fs::read(root.join("References/two.md")).unwrap(), bytes);
}
