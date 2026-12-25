//! Citations and bibliographies in the style of the settings, copied and written in a note.

use super::cite::source;
use super::*;

fn copied(cx: &mut Cx) -> String {
    cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
}

fn said(shell: &Entity<Shell>, tone: Tone, part: &str, cx: &mut Cx) {
    until(part, cx, |cx| shell.read_with(cx, |s, _| s.told(tone, part)));
}

fn open(shell: &Entity<Shell>, root: &Path, file: &str, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| s.open(&root.join(file), window, cx));
    settle(cx);
}

fn act(action: impl gpui::Action, cx: &mut Cx) {
    cx.update(|window, cx| window.dispatch_action(Box::new(action), cx));
    settle(cx);
}

fn library<'a>(cx: &'a mut TestAppContext, name: &str) -> (TempDir, Entity<Shell>, &'a mut Cx, impl Sized) {
    let (root, shell, cx, config) = start(cx, name);
    source(&root, "quist2020", "Quiet Harbours", "Ada Quist", 2020);
    source(&root, "vendel1998", "Winds", "Noé Vendel", 1998);
    write(&root, "Courses.md", "du pain\n");
    pass(1000, cx);
    (root, shell, cx, config)
}

#[gpui::test]
fn a_reference_is_copied_as_a_citation_an_entry_and_a_key(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "copy-one");
    open(&shell, &root, "References/quist2020.md", cx);
    act(CopyCitation, cx);
    said(&shell, Tone::Done, "Citation copiée (Chicago", cx);
    assert_eq!(copied(cx), "(Quist 2020)");
    act(CopyBibliography, cx);
    said(&shell, Tone::Done, "Bibliographie copiée : 1 référence", cx);
    assert_eq!(copied(cx).trim(), "Quist, Ada. 2020. “Quiet Harbours.”");
    act(CopyPandoc, cx);
    assert_eq!(copied(cx), "[@quist2020]");
    act(CopyEntry, cx);
    said(&shell, Tone::Done, "Entrée copiée", cx);
    assert!(copied(cx).contains("\"id\": \"quist2020\""), "{}", copied(cx));
    // Not a source: said, and the clipboard is as it was.
    open(&shell, &root, "Courses.md", cx);
    act(CopyCitation, cx);
    said(&shell, Tone::Info, "Ouvrez d'abord une note de référence", cx);
    assert!(copied(cx).contains("quist2020"));
}

#[gpui::test]
fn the_bibliography_of_a_note_is_what_it_cites_as_typed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "copy-draft");
    write(&root, "Brouillon.md", "Vu [@vendel1998] et [@perdu]");
    pass(1000, cx);
    open(&shell, &root, "Brouillon.md", cx);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input(" puis [[quist2020]].");
    act(CopyBibliographyMarkdown, cx);
    said(&shell, Tone::Info, "Absentes de votre bibliothèque : perdu", cx);
    let text = copied(cx);
    assert!(text.contains("Quist, Ada") && text.contains("Vendel, Noé"), "what is not saved yet counts: {text}");

    // Written in the note, at its end; again in its place; one step to undo each time.
    let note = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    let before = note(cx);
    act(InsertBibliography, cx);
    until("the bibliography", cx, |cx| note(cx) != before);
    let once = note(cx);
    assert!(once.starts_with(&before) && once.contains("## Bibliographie\n"), "{once}");
    assert_eq!(once.matches("Quist, Ada").count(), 1);
    cx.simulate_input("!");
    assert!(note(cx).starts_with(&format!("{before}!")), "the cursor stayed where it was");
    act(InsertBibliography, cx);
    until("the job", cx, |cx| shell.read_with(cx, |s, _| s.toasts.iter().all(|toast| toast.job.is_none())));
    assert_eq!(note(cx), once.replacen(&before, &format!("{before}!"), 1), "nothing to change");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(note(cx), before);
}

#[gpui::test]
fn a_folder_a_list_and_a_selection_have_a_bibliography(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "copy-many");
    write(&root, "Sources.base", "filters: file.inFolder(\"References\")\nviews:\n  - type: table\n    name: Tout\n");
    pass(1000, cx);
    open(&shell, &root, "Sources.base", cx);
    act(CopyBibliography, cx);
    said(&shell, Tone::Done, "2 références", cx);
    // The menu of the tree.
    let entries = |target: &str, cx: &mut Cx| {
        let target = root.join(target);
        shell.update_in(cx, |s, window, cx| {
            s.show_menu(crate::views::nav::Menu::on_entry(point(px(100.), px(100.)), Some(target)), window, cx);
            let label = command_table::label::<CopyBibliography>();
            let there = s.menu_groups(cx).into_iter().flatten().any(|(name, _)| name == label);
            s.menu = None;
            there
        })
    };
    assert!(entries("References", cx) && entries("Sources.base", cx) && entries("Courses.md", cx));
    // Several: the sources among them.
    let files = [root.join("References/quist2020.md"), root.join("Courses.md"), root.join("References/vendel1998.md")];
    let of = shell.read_with(cx, |s, _| s.with_bibliography(&files));
    assert_eq!(of.len(), 2);
    let text = ::library::citations::Kind::Citation;
    shell.update_in(cx, |s, window, cx| s.copy_formatted(of, text, library_citations::Form::Text, window, cx));
    said(&shell, Tone::Done, "Citation copiée", cx);
    assert_eq!(copied(cx), "(Quist 2020; Vendel 1998)");
}

#[gpui::test]
fn the_style_and_the_language_are_those_of_the_settings(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "copy-style");
    let style = include_str!("../../../../../../crates/library/tests/fixtures/csl/numeric.csl");
    write(&root, "Styles/numeric.csl", style);
    settings(&root, r#"{"citationStyle": "Styles/numeric.csl"}"#, cx);
    open(&shell, &root, "References/quist2020.md", cx);
    act(CopyCitation, cx);
    until("the style", cx, |cx| copied(cx).contains('1'));
    assert!(!copied(cx).contains("Quist"), "{}", copied(cx));
    // A style that is not there: said, with where to mend it.
    settings(&root, r#"{"citationStyle": "Styles/gone.csl"}"#, cx);
    act(CopyCitation, cx);
    said(&shell, Tone::Failed, "Styles/gone.csl", cx);
}
