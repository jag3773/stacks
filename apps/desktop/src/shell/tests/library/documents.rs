use super::*;
use crate::views::library::report::ReportView;
use made::{Options, PageOf, build_pdf, text};

fn pdf(pages: &[&str]) -> Vec<u8> {
    let page = |line: &&'static str| PageOf { text: vec![text(72., 700., line)], annots: vec![] };
    let pages: Vec<&'static str> = pages.iter().map(|line| &*Box::leak(line.to_string().into_boxed_str())).collect();
    build_pdf(&pages.iter().map(page).collect::<Vec<_>>(), &Options::default())
}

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
    write(&root, "Note.md", "# Note\n\nthe lamp\n");
    write(&root, "References/a.md", "---\ncitekey: a\nattachments: [\"[[Keeper.pdf]]\"]\n---\n");
    fs::write(root.join("Keeper.pdf"), pdf(&["Nothing here", "The keeper of the lamp"])).unwrap();
    watch(cx);
    ask(&shell, &server::empty(), cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("lamp");
    assert_eq!(listed(&shell, cx), (2, 2));
    assert_eq!(shell.read_with(cx, |s, _| s.vault_places()), ["3", "p. 2"]);
    cx.simulate_keystrokes("down down down enter");
    assert_eq!(shell.read_with(cx, |s, _| s.opened.clone()), [root.join("Keeper.pdf")]);
    click("vault-document-note-2", cx);
    until("its note", cx, |cx| shell.read_with(cx, |s, _| s.pane().path == Some(root.join("References/a.md"))));
    let before = fs::read(root.join("Keeper.pdf")).unwrap();
    cx.simulate_keystrokes("secondary-shift-f secondary-r");
    cx.simulate_input("port");
    cx.simulate_keystrokes("secondary-enter");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(fs::read_to_string(root.join("Note.md")).unwrap().contains("the port"));
    assert!(fs::read(root.join("Keeper.pdf")).unwrap() == before);
    cx.simulate_keystrokes("secondary-shift-f secondary-a");
    cx.simulate_input("not found");
    assert_eq!(listed(&shell, cx), (0, 0));
    cx.simulate_keystrokes("secondary-a backspace");
    assert_eq!(listed(&shell, cx), (0, 0));
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn a_document_is_opened_by_its_name_on_the_disk(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-spelling");
    let folder = root.join("Re\u{301}sume\u{301}s");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("Cafe\u{301}.pdf"), pdf(&["One lamp"])).unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("lamp");
    assert_eq!(listed(&shell, cx), (1, 1));
    cx.simulate_keystrokes("down enter");
    assert_eq!(shell.read_with(cx, |s, _| s.opened.clone()), [folder.join("Cafe\u{301}.pdf")]);
}

#[gpui::test]
fn the_documents_found_follow_the_vault(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-follow");
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("lamp");
    assert_eq!(listed(&shell, cx), (0, 0));
    fs::write(root.join("a.pdf"), pdf(&["One lamp"])).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (1, 1), "without a key");
    fs::write(root.join("a.pdf"), pdf(&["One lamp", "Two lamps, and one lamp"])).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (3, 1));
    fs::rename(root.join("a.pdf"), root.join("a.bin")).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (0, 0), "without a key");
    fs::rename(root.join("a.bin"), root.join("a.pdf")).unwrap();
    watch(cx);
    assert_eq!(listed(&shell, cx), (3, 1));
    write(&root, ".obsidian/app.json", r#"{"userIgnoreFilters": ["Cache/"]}"#);
    fs::create_dir(root.join("Cache")).unwrap();
    fs::rename(root.join("a.pdf"), root.join("Cache/a.pdf")).unwrap();
    watch(cx);
    shell.update(cx, |s, cx| s.load_habits(&root, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("lamps");
    assert_eq!(listed(&shell, cx), (0, 0));
}

#[gpui::test]
fn the_row_selected_is_kept(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-row");
    fs::write(root.join("b.pdf"), pdf(&["One lamp"])).unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("lamp");
    assert_eq!(listed(&shell, cx), (1, 1));
    cx.simulate_keystrokes("down");
    fs::write(root.join("a.pdf"), pdf(&["One lamp"])).unwrap();
    write(&root, "Note.md", "the lamp\n");
    watch(cx);
    assert_eq!(listed(&shell, cx), (3, 3));
    cx.simulate_keystrokes("enter");
    assert_eq!(shell.read_with(cx, |s, _| s.opened.clone()), [root.join("b.pdf")]);
}

#[gpui::test]
fn another_vault_has_its_own_documents(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-vaults");
    let other = TempDir::new("documents-vaults-other");
    fs::write(root.join("a.pdf"), pdf(&["One lamp"])).unwrap();
    fs::write(other.join("b.pdf"), pdf(&["One lamp", "One lamp"])).unwrap();
    watch(cx);
    let go = |to: &Path, cx: &mut Cx| {
        shell.update_in(cx, |s, window, cx| s.switch_to(to.to_path_buf(), window, cx));
        cx.run_until_parked();
        watch(cx);
        cx.simulate_keystrokes("secondary-shift-f");
    };
    go(&other, cx);
    go(&root, cx);
    cx.simulate_input("lamp");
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
    fs::write(root.join("scanned.pdf"), pdf(&[" "])).unwrap();
    fs::write(root.join("fake.epub"), "nothing").unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.run_until_parked();
    click("vault-documents", cx);
    let report = shell.read_with(cx, |s, _| s.dialog_of::<ReportView>()).expect("the list of them");
    let said = report.read_with(cx, |view, _| view.text());
    assert!(said.contains("scanned.pdf") && said.contains("fake.epub") && said.contains("No text in them"), "{said}");
}

#[gpui::test]
fn what_is_searched_in_part_is_said(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "documents-partly");
    let book = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/library/tests/fixtures/partial/sheet-missing.xlsx");
    fs::copy(book, root.join("accounts.xlsx")).unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("lamp");
    assert_eq!(listed(&shell, cx), (1, 1));
    click("vault-documents", cx);
    let report = shell.read_with(cx, |s, _| s.dialog_of::<ReportView>()).expect("the list of them");
    let said = report.read_with(cx, |view, _| view.text());
    assert!(said.contains("accounts.xlsx") && said.contains("Read only in part"), "{said}");
    assert!(said.contains("only part of the text") && !said.contains("does not see"), "{said}");
}

#[gpui::test]
fn highlights_are_expanded_and_taken_back(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-expand");
    let note = "---\ncitekey: a\nattachments: [\"[[a.pdf]]\"]\n---\nMine.\n";
    write(&root, "References/a.md", note);
    fs::write(root.join("a.pdf"), paper(true)).unwrap();
    watch(cx);
    ask(&shell, &server::empty(), cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("References/a.md"), window, cx));
    settle(cx);
    assert!(platform::companion::parabloom().is_some(), "Run `cargo xtask parabloom` first");
    shell.update_in(cx, |s, window, cx| s.expand_note(window, cx));
    let text = || fs::read_to_string(root.join("References/a.md")).unwrap();
    until("expanded", cx, |_| text().contains("The quick brown fox jumps."));
    assert!(fs::read(root.join("a.pdf")).unwrap() != paper(true));
    click("toast-undo", cx);
    message(&shell, Tone::Done, "Undone", cx);
    assert_eq!(text(), note);
    assert!(fs::read(root.join("a.pdf")).unwrap() == paper(true));
}

#[gpui::test]
fn the_vault_stays_until_the_highlights_are_expanded(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "documents-expand-switch");
    let other = TempDir::new("documents-expand-other");
    let note = "---\ncitekey: a\nattachments: [\"[[a.pdf]]\"]\n---\nMine.\n";
    write(&root, "References/a.md", note);
    fs::write(root.join("a.pdf"), paper(true)).unwrap();
    watch(cx);
    ask(&shell, &server::empty(), cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("References/a.md"), window, cx));
    settle(cx);
    let shelf = shell.read_with(cx, |s, _| s.library.shelf.clone().unwrap());
    let turn = futures::executor::block_on(shelf.library.exclusive()).unwrap();
    shell.update_in(cx, |s, window, cx| s.expand_note(window, cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.switch_to(other.to_path_buf(), window, cx));
    settle(cx);
    drop(turn);
    until("expanded", cx, |_| fs::read(root.join("a.pdf")).unwrap() != paper(true));
    until("the way back", cx, |cx| cx.debug_bounds("toast-undo").is_some());
    assert_eq!(shell.read_with(cx, |s, _| s.vault.clone()), Some(root.to_path_buf()));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "switch once it is done")));
    click("toast-undo", cx);
    message(&shell, Tone::Done, "Undone", cx);
    assert!(fs::read(root.join("a.pdf")).unwrap() == paper(true));
    shell.update_in(cx, |s, window, cx| s.switch_to(other.to_path_buf(), window, cx));
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.vault.clone()), Some(other.to_path_buf()));
}

#[gpui::test]
fn a_second_failure_leaves_the_first_way_back(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "documents-twice");
    shell.update(cx, |s, cx| {
        let kept = Some(Undo::Library(Default::default()));
        s.say_all(Tone::Failed, "Refused".into(), kept, None, cx);
        s.say(Tone::Failed, "Refused", cx);
        s.say(Tone::Failed, "Refused", cx);
        let held: Vec<bool> = s.toasts.iter().map(|toast| toast.undo.is_some()).collect();
        assert_eq!(held, [true, false]);
    });
}

#[gpui::test]
fn a_search_that_fails_is_done_once(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "documents-fails");
    fs::write(root.join("a.epub"), "no book").unwrap();
    watch(cx);
    let index = shell.read_with(cx, |s, _| s.indexing.index.clone().unwrap());
    let base = index.read(|index| index.file().with_file_name("documents.sqlite"));
    let mut bytes = fs::read(&base).unwrap();
    let names: Vec<usize> = (0..bytes.len() - 5).filter(|at| bytes[*at..].starts_with(b"grams")).collect();
    assert!(!names.is_empty());
    names.iter().for_each(|at| bytes[at + 4] = b'z');
    fs::write(&base, bytes).unwrap();
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("lamp");
    settle(cx);
    let state = shell.read_with(cx, |s, _| s.indexing.documents.state);
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.indexing.documents.state), state);
}
