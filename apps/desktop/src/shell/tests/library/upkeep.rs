//! The upkeep of the library: many notes at once, duplicates, a lookup again, repairs, the health page.

use super::*;
use crate::views::library::{batch::Batch, choose::Choose, duplicates::Duplicates, merge::Merge};

fn reference(root: &Path, name: &str, more: &str) {
    write(root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\ntitle: {name}\n{more}---\nTexte.\n"));
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is gone"))
}

fn open(shell: &Entity<Shell>, path: PathBuf, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| s.open(&path, window, cx));
    settle(cx);
}

/// The last « Undo » offered, by the button of its message.
fn undo(cx: &mut Cx) {
    click("toast-undo", cx);
}

#[gpui::test]
fn a_batch_is_shown_done_and_taken_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-batch");
    reference(&root, "un", "status: unread\n");
    reference(&root, "deux", "status: reading\n");
    write(&root, "Climat.md", "# Climat\n\n[[un]]\n");
    watch(cx);
    open(&shell, root.join("References/un.md"), cx);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("À relire.");
    // From a note that is no reference: those it links to come first, and it is the collection proposed.
    open(&shell, root.join("Climat.md"), cx);
    command("modifier des références par lot", cx);
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Batch>()).expect("the dialog");
    until("the preview", cx, |cx| view.read_with(cx, |v, _| v.shown().is_some()));
    let labels = view.read_with(cx, |v, _| v.labels());
    assert_eq!(labels, ["Références citées par Climat", "Toutes les références de References"]);
    click("batch-scope-1", cx);
    click("batch-deed-1", cx);
    let todo = |cx: &mut Cx| view.read_with(cx, |v, _| v.shown().map(|plan| plan.todo().count()));
    until("another preview", cx, |cx| todo(cx) == Some(2));
    let before = [read(&root, "References/un.md"), read(&root, "References/deux.md")];
    assert!(before[0].ends_with("À relire."), "what was typed is saved first");
    assert!(!before[0].contains("[[Climat]]"));
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Ajouter à une collection : 2 modifié(s)", cx);
    let after = read(&root, "References/un.md");
    assert!(after.contains("[[Climat]]") && after.ends_with("À relire."), "{after}");
    undo(cx);
    message(&shell, Tone::Done, "Annulé : 2 comme avant", cx);
    assert_eq!([read(&root, "References/un.md"), read(&root, "References/deux.md")], before);
}

/// A new citekey renames the note: its tab and the links follow, and all of it comes back.
#[gpui::test]
fn a_new_citekey_is_followed_and_taken_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-citekey");
    reference(&root, "un", "authors: [Ada Quist]\nyear: 2020\n");
    write(&root, "Climat.md", "[[un]]\n");
    watch(cx);
    open(&shell, root.join("References/un.md"), cx);
    command("régénérer la clé", cx);
    message(&shell, Tone::Done, "Nouvelle clé : quist2020", cx);
    let shown = shell.read_with(cx, |s, _| s.pane().path.clone()).unwrap();
    assert!(shown.to_string_lossy().contains("quist2020") && shown.is_file(), "{shown:?}");
    assert!(read(&root, "Climat.md").contains("[[quist2020"));
    undo(cx);
    message(&shell, Tone::Done, "Annulé", cx);
    assert_eq!(read(&root, "Climat.md"), "[[un]]\n");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("References/un.md")));
    assert!(!shown.exists());
}

fn twins(root: &Path) {
    let more = "doi: 10.5555/quiet\npublisher: Anvil\n";
    write(root, "References/un.md", &format!("---\ncitekey: un\ntitle: Port calme\n{more}---\nPremier.\n"));
    let more = "doi: 10.5555/quiet\npages: 12-20\n";
    write(root, "References/deux.md", &format!("---\ncitekey: autre\ntitle: Ports calmes\n{more}---\nSecond.\n"));
    write(root, "Climat.md", "[[deux]]\n");
}

#[gpui::test]
fn duplicates_are_compared_merged_and_taken_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-duplicates");
    twins(&root);
    watch(cx);
    let before = read(&root, "References/un.md");
    open(&shell, root.join("References/deux.md"), cx);
    command("examiner les références en double", cx);
    let list = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.dialog_of::<Duplicates>().map(|v| v.read(cx).count()));
    until("the list", cx, |cx| list(cx) == Some(1));
    cx.simulate_keystrokes("enter");
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Merge>()).expect("the merge");
    // The other note's title is taken.
    click("merge-0-0", cx);
    let taken = view.read_with(cx, |v, _| v.chosen()[0].take.iter().map(|c| c.property.clone()).collect::<Vec<_>>());
    assert_eq!(taken, ["title"]);
    assert!(root.join("References/deux.md").exists() && read(&root, "References/un.md") == before);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "fusionnée", cx);
    let after = read(&root, "References/un.md");
    for part in ["title: Ports calmes", "publisher: Anvil", "pages: 12-20", "Premier.", "Second."] {
        assert!(after.contains(part), "{part} in {after}");
    }
    assert!(!root.join("References/deux.md").exists());
    assert_eq!(read(&root, "Climat.md"), "[[un]]\n");
    // The list comes back, and says there is no other.
    until("no other", cx, |cx| cx.debug_bounds("duplicates-none").is_some());
    cx.simulate_keystrokes("escape");
    undo(cx);
    message(&shell, Tone::Done, "Annulé", cx);
    assert_eq!(read(&root, "References/un.md"), before);
    assert_eq!(read(&root, "Climat.md"), "[[deux]]\n");
    assert!(root.join("References/deux.md").exists());
}

/// The one that is read goes: its tab shows the one that stays. A single source is said to be alone.
#[gpui::test]
fn the_duplicates_of_the_open_reference_are_merged(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-merge-here");
    twins(&root);
    reference(&root, "seul", "");
    watch(cx);
    open(&shell, root.join("References/seul.md"), cx);
    command("fusionner les doublons", cx);
    message(&shell, Tone::Info, "Aucun doublon", cx);
    open(&shell, root.join("References/deux.md"), cx);
    command("fusionner les doublons", cx);
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()) && root.join("References/deux.md").exists());
    command("fusionner les doublons", cx);
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "fusionnée", cx);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("References/un.md")));
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
}

/// Only what is empty is on; the rest waits for the user, and nothing is written before the button.
#[gpui::test]
fn a_lookup_again_shows_what_differs(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-refresh");
    let server = crossref();
    ask(&shell, &server, cx);
    write(&root, "References/un.md", "---\ncitekey: un\ntitle: Mon titre\ndoi: 10.5555/quiet\n---\n");
    reference(&root, "sans", "");
    watch(cx);
    open(&shell, root.join("References/un.md"), cx);
    let before = read(&root, "References/un.md");
    command("actualiser les métadonnées", cx);
    until("the differences", cx, |cx| cx.debug_bounds("choose-0").is_some());
    assert_eq!(read(&root, "References/un.md"), before);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "mises à jour", cx);
    let after = read(&root, "References/un.md");
    assert!(after.contains("title: Mon titre") && after.contains("Journal of Tides"), "{after}");
    undo(cx);
    message(&shell, Tone::Done, "Annulé", cx);
    assert_eq!(read(&root, "References/un.md"), before);
    // Without an identifier, it says so.
    open(&shell, root.join("References/sans.md"), cx);
    command("actualiser les métadonnées", cx);
    until("why not", cx, |cx| cx.debug_bounds("dialog-error").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Choose>().is_none()));
}

/// The page lists what is wrong, follows the vault, and its lines repair.
#[gpui::test]
fn the_health_of_the_library_is_a_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-health");
    cx.simulate_resize(size(px(1360.), px(2400.)));
    twins(&root);
    write(&root, "References/perdu.md", "---\ncitekey: perdu\ntitle: Perdu\npdf: \"[[perdu.pdf]]\"\n---\n");
    fs::create_dir_all(root.join("Attachments")).unwrap();
    fs::write(root.join("Attachments/perdu.pdf"), paper(false)).unwrap();
    write(&root, "References/Sans clé.md", "---\ntitle: Sans clé\nauthors: [Ada Quist]\nyear: 2020\n---\n");
    write(&root, "Vide.md", "");
    watch(cx);
    command("vérifier la santé de la bibliothèque", cx);
    until("the check", cx, |cx| cx.debug_bounds("library-health-duplicates").is_some());
    for section in ["library-health-no-citekey", "library-health-misnamed", "library-health-legacy"] {
        assert!(cx.debug_bounds(section).is_some(), "{section}");
    }
    // The page of the vault is another one.
    shell.update_in(cx, |s, window, cx| s.open_health(window, cx));
    until("the vault's", cx, |cx| cx.debug_bounds("health-kind-Empty").is_some());
    assert!(cx.debug_bounds("library-health-duplicates").is_none());
    command("vérifier la santé de la bibliothèque", cx);
    until("back", cx, |cx| cx.debug_bounds("library-health-duplicates").is_some());
    // A line gives a citekey; the page follows.
    click("library-health-no-citekey-0-2", cx);
    message(&shell, Tone::Done, "Nouvelle clé : quistSansCle2020", cx);
    watch(cx);
    until("the page follows", cx, |cx| cx.debug_bounds("library-health-no-citekey").is_none());
    // The attachments are reviewed, then repaired.
    click("library-health-repair", cx);
    until("the repairs", cx, |cx| cx.debug_bounds("choose-0").is_some());
    assert!(read(&root, "References/perdu.md").contains("pdf: "));
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "faite", cx);
    let after = read(&root, "References/perdu.md");
    assert!(after.contains("attachments:") && !after.contains("pdf: "), "{after}");
    // A line opens the review of two notes.
    watch(cx);
    until("the page", cx, |cx| cx.debug_bounds("library-health-legacy").is_none());
    click("library-health-duplicates-0-0", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Merge>().is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    // The report as a note.
    click("library-health-save", cx);
    message(&shell, Tone::Done, "Rapport écrit", cx);
    let report = read(&root, "Stacks health check.md");
    assert!(
        report.starts_with("---\nstacks: health-check\n") && report.contains("Port calme") | report.contains("deux")
    );
}

/// What the menu of files offers, on a reference, on two, on their folder and elsewhere.
#[gpui::test]
fn the_menu_of_files_knows_the_references(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-menu");
    reference(&root, "un", "");
    write(&root, "Climat.md", "# Climat\n");
    fs::create_dir_all(root.join("Vide")).unwrap();
    watch(cx);
    let offered = |file: &str, cx: &mut Cx| {
        shell.read_with(cx, |s, _| s.library_entries(&[root.join(file)]).iter().map(|e| e.0).collect::<Vec<_>>())
    };
    let batch = "Modifier des références par lot";
    until("the folder", cx, |cx| offered("References", cx) == [batch]);
    let one =
        ["Actualiser les métadonnées", "Trouver le PDF", "Copier la citation", "Envoyer le PDF sur la tablette", batch];
    assert_eq!(offered("References/un.md", cx), one);
    assert_eq!([offered("Climat.md", cx), offered("Vide", cx)], [Vec::<&str>::new(), vec![]]);
}
