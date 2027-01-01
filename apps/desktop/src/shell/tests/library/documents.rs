//! The documents of the vault in its search: found under the notes with their page, opened by the system, and what is
//! said of those that cannot be searched. And Parabloom, which writes in them.

use super::*;
use crate::views::library::report::ReportView;
use made::{Options, PageOf, build_pdf, text};

fn pdf(pages: &[&str]) -> Vec<u8> {
    let page = |line: &&'static str| PageOf { text: vec![text(72., 700., line)], annots: vec![] };
    let pages: Vec<&'static str> = pages.iter().map(|line| &*Box::leak(line.to_string().into_boxed_str())).collect();
    build_pdf(&pages.iter().map(page).collect::<Vec<_>>(), &Options::default())
}

/// Matches, then notes and documents, of the panel.
fn listed(shell: &Entity<Shell>, cx: &mut Cx) -> (usize, usize) {
    cx.run_until_parked();
    let state = shell.read_with(cx, |s, cx| s.vault_state(cx)).unwrap();
    (state.1, state.2)
}

#[gpui::test]
fn a_document_is_found_under_the_notes(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-find");
    write(&root, "Note.md", "# Note\n\nle phare\n");
    write(&root, "References/a.md", "---\ncitekey: a\nattachments: [\"[[Gardien.pdf]]\"]\n---\n");
    fs::write(root.join("Gardien.pdf"), pdf(&["Rien ici", "Le gardien du phare"])).unwrap();
    watch(cx);
    ask(&shell, &server::empty(), cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("phare");
    assert_eq!(listed(&shell, cx), (2, 2));
    // The note and its match, then the document and its own.
    assert_eq!(shell.read_with(cx, |s, _| s.vault_places()), ["3", "p. 2"]);
    cx.simulate_keystrokes("down down down enter");
    assert_eq!(shell.read_with(cx, |s, _| s.opened.clone()), [root.join("Gardien.pdf")]);
    // Its note, from its header.
    click("vault-document-note-2", cx);
    until("its note", cx, |cx| shell.read_with(cx, |s, _| s.pane().path == Some(root.join("References/a.md"))));
    // Replaced in the notes, never in a document.
    let before = fs::read(root.join("Gardien.pdf")).unwrap();
    cx.simulate_keystrokes("secondary-shift-f secondary-r");
    cx.simulate_input("port");
    cx.simulate_keystrokes("secondary-enter");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(fs::read_to_string(root.join("Note.md")).unwrap().contains("le port"));
    assert!(fs::read(root.join("Gardien.pdf")).unwrap() == before);
    // Another search, then none.
    cx.simulate_keystrokes("secondary-shift-f secondary-a");
    cx.simulate_input("introuvable");
    assert_eq!(listed(&shell, cx), (0, 0));
    cx.simulate_keystrokes("secondary-a backspace");
    assert_eq!(listed(&shell, cx), (0, 0));
}

#[gpui::test]
fn the_documents_found_follow_the_vault(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-follow");
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("phare");
    assert_eq!(listed(&shell, cx), (0, 0));
    fs::write(root.join("a.pdf"), pdf(&["Un phare"])).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (1, 1), "without a key");
    // Rewritten, its name the same.
    fs::write(root.join("a.pdf"), pdf(&["Un phare", "Deux phares, et un phare"])).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (3, 1));
    // Gone.
    fs::rename(root.join("a.pdf"), root.join("a.bin")).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (0, 0), "without a key");
    fs::rename(root.join("a.bin"), root.join("a.pdf")).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (3, 1));
    // Left out by Obsidian's settings, as the notes are.
    write(&root, ".obsidian/app.json", r#"{"userIgnoreFilters": ["Cache/"]}"#);
    fs::create_dir(root.join("Cache")).unwrap();
    fs::rename(root.join("a.pdf"), root.join("Cache/a.pdf")).unwrap();
    watch(cx);
    shell.update(cx, |s, cx| s.load_habits(&root, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("phares");
    assert_eq!(listed(&shell, cx), (0, 0));
}

/// What is selected stays so when notes and documents come above it.
#[gpui::test]
fn the_row_selected_is_kept(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-row");
    fs::write(root.join("b.pdf"), pdf(&["Un phare"])).unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("phare");
    assert_eq!(listed(&shell, cx), (1, 1));
    cx.simulate_keystrokes("down");
    fs::write(root.join("a.pdf"), pdf(&["Un phare"])).unwrap();
    write(&root, "Note.md", "le phare\n");
    watch(cx);
    assert_eq!(listed(&shell, cx), (3, 3));
    cx.simulate_keystrokes("enter");
    assert_eq!(shell.read_with(cx, |s, _| s.opened.clone()), [root.join("b.pdf")]);
}

/// Both vaults were read before, so that nothing else tells the search to start again.
#[gpui::test]
fn another_vault_has_its_own_documents(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-vaults");
    let other = TempDir::new("documents-vaults-other");
    fs::write(root.join("a.pdf"), pdf(&["Un phare"])).unwrap();
    fs::write(other.join("b.pdf"), pdf(&["Un phare", "Un phare"])).unwrap();
    watch(cx);
    let go = |to: &Path, cx: &mut Cx| {
        shell.update_in(cx, |s, window, cx| s.switch_to(to.to_path_buf(), window, cx));
        cx.run_until_parked();
        watch(cx);
        // Each vault has the panel it was left with; the search keeps what was typed.
        cx.simulate_keystrokes("secondary-shift-f");
    };
    go(&other, cx);
    go(&root, cx);
    cx.simulate_input("phare");
    assert_eq!(listed(&shell, cx), (1, 1));
    go(&other, cx);
    assert_eq!(listed(&shell, cx), (2, 1));
    go(&root, cx);
    assert_eq!(listed(&shell, cx), (1, 1));
}

#[gpui::test]
fn what_cannot_be_searched_is_said(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-left");
    fs::write(root.join("numérisé.pdf"), pdf(&[" "])).unwrap();
    fs::write(root.join("faux.epub"), "rien").unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.run_until_parked();
    click("vault-documents", cx);
    let report = shell.read_with(cx, |s, _| s.dialog_of::<ReportView>()).expect("the list of them");
    let said = report.read_with(cx, |view, _| view.text());
    assert!(said.contains("numérisé.pdf") && said.contains("faux.epub") && said.contains("Sans texte"), "{said}");
}

/// The highlight of a source's PDF grows to its paragraph, in the PDF and in the note, and « Undo » gives both back.
#[gpui::test]
fn highlights_are_expanded_and_taken_back(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-expand");
    let note = "---\ncitekey: a\nattachments: [\"[[a.pdf]]\"]\n---\nMoi.\n";
    write(&root, "References/a.md", note);
    fs::write(root.join("a.pdf"), paper(true)).unwrap();
    watch(cx);
    ask(&shell, &server::empty(), cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("References/a.md"), window, cx));
    settle(cx);
    let there = shell.read_with(cx, |s, _| s.library.shelf.as_ref().unwrap().parabloom().is_some());
    shell.update_in(cx, |s, window, cx| s.expand_note(window, cx));
    if !there {
        message(&shell, Tone::Failed, "cargo install parabloom", cx);
        return eprintln!("not tested: Parabloom is not on this computer");
    }
    let text = || fs::read_to_string(root.join("References/a.md")).unwrap();
    until("expanded", cx, |_| text().contains("The quick brown fox jumps."));
    assert!(fs::read(root.join("a.pdf")).unwrap() != paper(true));
    click("toast-undo", cx);
    message(&shell, Tone::Done, "Annulé", cx);
    assert_eq!(text(), note);
    assert!(fs::read(root.join("a.pdf")).unwrap() == paper(true));
}
