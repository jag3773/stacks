use super::*;
use crate::views::library::{batch::Batch, choose::Choose, duplicates::Duplicates, merge::Merge};

fn reference(root: &Path, name: &str, more: &str) {
    write(root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\ntitle: {name}\n{more}---\nText.\n"));
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is gone"))
}

fn open(shell: &Entity<Shell>, path: PathBuf, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| s.open(&path, window, cx));
    settle(cx);
}

fn undo(cx: &mut Cx) {
    click("toast-undo", cx);
}

#[gpui::test]
fn a_batch_is_shown_done_and_taken_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-batch");
    reference(&root, "one", "status: unread\n");
    reference(&root, "copy", "status: reading\n");
    write(&root, "Climate.md", "# Climate\n\n[[one]]\n");
    watch(cx);
    open(&shell, root.join("References/one.md"), cx);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("Reread at the café.");
    open(&shell, root.join("Climate.md"), cx);
    command("batch edit references", cx);
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Batch>()).expect("the dialog");
    until("the preview", cx, |cx| view.read_with(cx, |v, _| v.shown().is_some()));
    let labels = view.read_with(cx, |v, _| v.labels());
    assert_eq!(labels, ["References linked from Climate", "All references in References"]);
    click("batch-scope-1", cx);
    click("batch-deed-1", cx);
    let todo = |cx: &mut Cx| view.read_with(cx, |v, _| v.shown().map(|plan| plan.todo().count()));
    until("another preview", cx, |cx| todo(cx) == Some(2));
    let before = [read(&root, "References/one.md"), read(&root, "References/copy.md")];
    assert!(before[0].ends_with("Reread at the café."), "what was typed is saved first");
    assert!(!before[0].contains("[[Climate]]"));
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Add to collection: 2 changed", cx);
    let after = read(&root, "References/one.md");
    assert!(after.contains("[[Climate]]") && after.ends_with("Reread at the café."), "{after}");
    undo(cx);
    message(&shell, Tone::Done, "Undone: 2 as before", cx);
    assert_eq!([read(&root, "References/one.md"), read(&root, "References/copy.md")], before);
}

#[gpui::test]
fn a_new_citekey_is_followed_and_taken_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-citekey");
    reference(&root, "one", "authors: [Ada Quist]\nyear: 2020\n");
    write(&root, "Climate.md", "[[one]]\n");
    watch(cx);
    open(&shell, root.join("References/one.md"), cx);
    command("regenerate citekey", cx);
    message(&shell, Tone::Done, "New citekey: quistOne2020", cx);
    let shown = shell.read_with(cx, |s, _| s.pane().path.clone()).unwrap();
    assert!(shown.to_string_lossy().contains("quistOne2020") && shown.is_file(), "{shown:?}");
    assert!(read(&root, "Climate.md").contains("[[quistOne2020"));
    undo(cx);
    message(&shell, Tone::Done, "Undone", cx);
    assert_eq!(read(&root, "Climate.md"), "[[one]]\n");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("References/one.md")));
    assert!(!shown.exists());
}

fn twins(root: &Path) {
    let more = "doi: 10.5555/quiet\npublisher: Anvil\n";
    write(root, "References/one.md", &format!("---\ncitekey: one\ntitle: Quiet port\n{more}---\nFirst.\n"));
    let more = "doi: 10.5555/quiet\npages: 12-20\n";
    write(root, "References/copy.md", &format!("---\ncitekey: also\ntitle: Quiet ports\n{more}---\nSecond.\n"));
    write(root, "Climate.md", "[[copy]]\n");
}

#[gpui::test]
fn duplicates_are_compared_merged_and_taken_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-duplicates");
    twins(&root);
    watch(cx);
    let before = read(&root, "References/one.md");
    open(&shell, root.join("References/copy.md"), cx);
    command("review duplicate references", cx);
    let list = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.dialog_of::<Duplicates>().map(|v| v.read(cx).count()));
    until("the list", cx, |cx| list(cx) == Some(1));
    cx.simulate_keystrokes("enter");
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Merge>()).expect("the merge");
    click("merge-0-0", cx);
    let taken = view.read_with(cx, |v, _| v.chosen()[0].take.iter().map(|c| c.property.clone()).collect::<Vec<_>>());
    assert_eq!(taken, ["title"]);
    assert!(root.join("References/copy.md").exists() && read(&root, "References/one.md") == before);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Merged", cx);
    let after = read(&root, "References/one.md");
    for part in ["title: Quiet ports", "publisher: Anvil", "pages: 12-20", "First.", "Second."] {
        assert!(after.contains(part), "{part} in {after}");
    }
    assert!(!root.join("References/copy.md").exists());
    assert_eq!(read(&root, "Climate.md"), "[[one]]\n");
    until("no dialog", cx, |cx| shell.read_with(cx, |s, _| s.dialog.is_none()));
    undo(cx);
    message(&shell, Tone::Done, "Undone", cx);
    assert_eq!(read(&root, "References/one.md"), before);
    assert_eq!(read(&root, "Climate.md"), "[[copy]]\n");
    assert!(root.join("References/copy.md").exists());
}

#[gpui::test]
fn the_duplicates_of_the_open_reference_are_merged(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-merge-here");
    twins(&root);
    reference(&root, "alone", "");
    watch(cx);
    open(&shell, root.join("References/alone.md"), cx);
    command("merge duplicates of current", cx);
    message(&shell, Tone::Info, "No duplicate", cx);
    open(&shell, root.join("References/copy.md"), cx);
    command("merge duplicates of current", cx);
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()) && root.join("References/copy.md").exists());
    command("merge duplicates of current", cx);
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Merged", cx);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("References/one.md")));
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
}

#[gpui::test]
fn a_lookup_again_shows_what_differs(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-refresh");
    let server = crossref();
    ask(&shell, &server, cx);
    write(&root, "References/one.md", "---\ncitekey: one\ntitle: My title\ndoi: 10.5555/quiet\n---\n");
    reference(&root, "bare", "");
    watch(cx);
    open(&shell, root.join("References/one.md"), cx);
    let before = read(&root, "References/one.md");
    command("refresh metadata", cx);
    until("the differences", cx, |cx| cx.debug_bounds("choose-0").is_some());
    assert_eq!(read(&root, "References/one.md"), before);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "updated", cx);
    let after = read(&root, "References/one.md");
    assert!(after.contains("title: My title") && after.contains("Journal of Tides"), "{after}");
    undo(cx);
    message(&shell, Tone::Done, "Undone", cx);
    assert_eq!(read(&root, "References/one.md"), before);
    open(&shell, root.join("References/bare.md"), cx);
    command("refresh metadata", cx);
    until("why not", cx, |cx| cx.debug_bounds("dialog-error").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Choose>().is_none()));
}

#[gpui::test]
fn the_health_of_the_library_is_a_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-health");
    cx.simulate_resize(size(px(1360.), px(2400.)));
    twins(&root);
    write(&root, "References/lost.md", "---\ncitekey: lost\ntitle: Lost\npdf: \"[[lost.pdf]]\"\n---\n");
    fs::create_dir_all(root.join("Attachments")).unwrap();
    fs::write(root.join("Attachments/lost.pdf"), paper(false)).unwrap();
    write(&root, "References/Café tides.md", "---\ntitle: Café tides\nauthors: [Ada Quist]\nyear: 2020\n---\n");
    write(&root, "Empty.md", "");
    watch(cx);
    command("check library health", cx);
    until("the check", cx, |cx| cx.debug_bounds("library-health-duplicates").is_some());
    for section in ["library-health-no-citekey", "library-health-misnamed", "library-health-legacy"] {
        assert!(cx.debug_bounds(section).is_some(), "{section}");
    }
    shell.update_in(cx, |s, window, cx| s.open_health(window, cx));
    until("the vault's", cx, |cx| cx.debug_bounds("health-kind-Empty").is_some());
    assert!(cx.debug_bounds("library-health-duplicates").is_none());
    command("check library health", cx);
    until("back", cx, |cx| cx.debug_bounds("library-health-duplicates").is_some());
    click("library-health-no-citekey-0-2", cx);
    message(&shell, Tone::Done, "New citekey: quistCafeTides2020", cx);
    watch(cx);
    until("the page follows", cx, |cx| cx.debug_bounds("library-health-no-citekey").is_none());
    click("library-health-repair", cx);
    until("the repairs", cx, |cx| cx.debug_bounds("choose-0").is_some());
    assert!(read(&root, "References/lost.md").contains("pdf: "));
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "done", cx);
    let after = read(&root, "References/lost.md");
    assert!(after.contains("attachments:") && !after.contains("pdf: "), "{after}");
    watch(cx);
    until("the page", cx, |cx| cx.debug_bounds("library-health-legacy").is_none());
    click("library-health-duplicates-0-0", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Merge>().is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    click("library-health-save", cx);
    message(&shell, Tone::Done, "Report written", cx);
    let report = read(&root, "Stacks health check.md");
    assert!(
        report.starts_with("---\nstacks: health-check\n") && report.contains("Quiet port") | report.contains("copy")
    );
}

#[gpui::test]
fn the_menu_of_files_knows_the_references(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-menu");
    reference(&root, "one", "");
    write(&root, "Climate.md", "# Climate\n");
    fs::create_dir_all(root.join("Empty")).unwrap();
    watch(cx);
    let offered = |file: &str, cx: &mut Cx| {
        shell.read_with(cx, |s, _| s.library_entries(&[root.join(file)]).iter().map(|e| e.0).collect::<Vec<_>>())
    };
    let batch = "Batch edit references";
    until("the folder", cx, |cx| offered("References", cx) == [batch]);
    let one = ["Refresh metadata", "Find the PDF", "Copy the citation", "Send the PDF to the tablet", batch];
    assert_eq!(offered("References/one.md", cx), one);
    assert_eq!([offered("Climate.md", cx), offered("Empty", cx)], [Vec::<&str>::new(), vec![]]);
}
