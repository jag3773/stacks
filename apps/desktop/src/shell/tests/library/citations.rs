//! Citations and bibliographies in the style of the settings, copied and written in a note.

use super::cite::source;
use super::*;
use crate::views::library::ask::Ask;
use crate::views::library::new_reference::NewReference;
use ::library::settings::Settings;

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

#[gpui::test]
fn the_bibliography_file_is_written_when_asked(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "export");
    settings(&root, r#"{"exportPath": ""}"#, cx);
    act(ExportBibliography, cx);
    said(&shell, Tone::Failed, "Choisissez d'abord un fichier de bibliographie", cx);
    settings(&root, r#"{"exportPath": "out/library.bib", "exportFormat": "bibtex"}"#, cx);
    act(ExportBibliography, cx);
    said(&shell, Tone::Done, "2 références écrites dans out/library.bib (BibTeX)", cx);
    let file = fs::read_to_string(root.join("out/library.bib")).unwrap();
    assert!(file.contains("{quist2020,") && file.contains("{vendel1998,"), "{file}");
    act(ExportBibliography, cx);
    said(&shell, Tone::Done, "déjà à jour", cx);
    // A filter, and a source without a citekey: a report says what to check.
    write(&root, "References/sans.md", "---\ntitle: Sans clé\nyear: 1998\n---\n");
    settings(&root, r#"{"exportPath": "out/library.json", "exportFilter": "year: 1998"}"#, cx);
    act(ExportBibliography, cx);
    said(&shell, Tone::Done, "1 laissées de côté par le filtre", cx);
    assert!(cx.debug_bounds("dialog-report").is_some());
    let file = fs::read_to_string(root.join("out/library.json")).unwrap();
    assert!(file.contains("vendel1998") && !file.contains("quist2020"), "{file}");
}

/// A file the app did not write is not replaced without a yes, whoever asks for the export.
#[gpui::test]
fn a_file_of_another_program_is_not_replaced_unasked(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "export-foreign");
    let theirs = r#"[{"id": "zotero"}]"#;
    let file = root.join("library.json");
    write(&root, "library.json", theirs);
    settings(&root, r#"{"exportPath": "library.json", "autoExport": true}"#, cx);
    pass(6000, cx);
    source(&root, "ong1982", "Orality", "Walter Ong", 1982);
    by_itself("said", cx, |cx| {
        shell.read_with(cx, |s, _| s.told(Tone::Failed, "library.json est peut-être le fichier d'un autre programme"))
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    // Its button asks; cancelled, the file stays.
    click("toast-offer", cx);
    until("the question", cx, |cx| cx.debug_bounds("dialog-ask").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    act(ExportBibliography, cx);
    until("the question", cx, |cx| cx.debug_bounds("dialog-ask").is_some());
    cx.simulate_keystrokes("enter");
    said(&shell, Tone::Done, "3 références écrites dans library.json", cx);
    assert!(fs::read_to_string(&file).unwrap().contains("ong1982"));
    // It is the app's own from now on: it follows the sources again.
    source(&root, "ong1983", "Orality", "Walter Ong", 1983);
    by_itself("the file", cx, |_| fs::read_to_string(&file).is_ok_and(|text| text.contains("ong1983")));
}

/// `settings`, and waits for them to be in use: on a busy computer the watcher takes its time.
fn choose(shell: &Entity<Shell>, root: &Path, json: &str, seen: impl Fn(&Settings) -> bool, cx: &mut Cx) {
    settings(root, json, cx);
    by_itself("the settings", cx, |cx| seen(&set(shell, cx)));
}

/// A yes is for the file that was asked about: one written since, or another one, is asked about too.
#[gpui::test]
fn a_yes_to_replace_is_for_the_file_asked_about(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "export-agreed");
    let (first, second) = (root.join("library.json"), root.join("autre.json"));
    write(&root, "library.json", "[1]");
    write(&root, "autre.json", "[2]");
    settings(&root, r#"{"exportPath": "library.json"}"#, cx);
    let asked = |name: &str, cx: &mut Cx| {
        let title = format!("Remplacer {name} ?");
        until(&title, cx, |cx| {
            shell.read_with(cx, |s, cx| s.dialog_of::<Ask>().is_some_and(|ask| ask.read(cx).title() == title))
        });
    };
    act(ExportBibliography, cx);
    asked("library.json", cx);
    // The other program writes again while the question is open.
    fs::write(&first, "[1, 1]").unwrap();
    cx.simulate_keystrokes("enter");
    settle(cx);
    asked("library.json", cx);
    assert_eq!(fs::read_to_string(&first).unwrap(), "[1, 1]");
    // A sync brings the name of another file.
    choose(&shell, &root, r#"{"exportPath": "autre.json"}"#, |s| s.export_path == "autre.json", cx);
    cx.simulate_keystrokes("enter");
    asked("autre.json", cx);
    assert_eq!(fs::read_to_string(&first).unwrap(), "[1, 1]");
    assert_eq!(fs::read_to_string(&second).unwrap(), "[2]");
    cx.simulate_keystrokes("enter");
    said(&shell, Tone::Done, "écrites dans autre.json", cx);
    assert_eq!(fs::read_to_string(&first).unwrap(), "[1, 1]");
}

/// The settings are synced: an export that changed them each time would put two computers in conflict.
#[gpui::test]
fn the_settings_change_once_however_many_exports(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "export-synced");
    let (file, kept) = (root.join("library.json"), root.join(::library::settings::SETTINGS_PATH));
    choose(&shell, &root, r#"{"exportPath": "library.json", "autoExport": true}"#, |s| s.auto_export, cx);
    act(ExportBibliography, cx);
    said(&shell, Tone::Done, "écrites dans library.json", cx);
    let once = fs::read_to_string(&kept).unwrap();
    source(&root, "ong1982", "Orality", "Walter Ong", 1982);
    by_itself("the file", cx, |_| fs::read_to_string(&file).is_ok_and(|text| text.contains("ong1982")));
    assert_eq!(fs::read_to_string(&kept).unwrap(), once);
    // The file another computer exported comes with a sync: it is the library's too.
    fs::write(&file, "[]").unwrap();
    source(&root, "ong1983", "Orality", "Walter Ong", 1983);
    by_itself("the file again", cx, |_| fs::read_to_string(&file).is_ok_and(|text| text.contains("ong1983")));
    assert_eq!(fs::read_to_string(&kept).unwrap(), once);
}

/// What an earlier version left: a file with no mark, or with the mark one build made of its content. One question.
#[gpui::test]
fn a_file_of_an_earlier_version_is_asked_about_once(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "export-earlier");
    for mark in ["", "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"] {
        write(&root, "library.json", "[1]");
        let json = format!(r#"{{"exportPath": "library.json", "app": {{"exported": "{mark}"}}}}"#);
        choose(&shell, &root, &json, |s| s.app.exported == mark, cx);
        act(ExportBibliography, cx);
        until("the question", cx, |cx| cx.debug_bounds("dialog-ask").is_some());
        cx.simulate_keystrokes("enter");
        said(&shell, Tone::Done, "écrites dans library.json", cx);
        shell.update(cx, |s, _| s.toasts.clear());
        write(&root, "library.json", "[2]");
        act(ExportBibliography, cx);
        said(&shell, Tone::Done, "écrites dans library.json", cx);
        assert!(cx.debug_bounds("dialog-ask").is_none());
        shell.update(cx, |s, _| s.toasts.clear());
    }
}

#[gpui::test]
fn the_file_follows_the_sources_when_the_settings_say_so(cx: &mut TestAppContext) {
    let (root, _shell, cx, _config) = library(cx, "export-auto");
    let file = root.join("library.json");
    let auto = r#"{"exportPath": "library.json", "autoExport": true}"#;
    settings(&root, auto, cx);
    pass(6000, cx);
    assert!(!file.exists(), "nothing changed yet");
    source(&root, "ong1982", "Orality", "Walter Ong", 1982);
    // One round of the watcher, and some.
    cx.executor().advance_clock(WATCH + Duration::from_secs(1));
    settle(cx);
    assert!(!file.exists(), "one may still be typing");
    by_itself("the file", cx, |_| fs::read_to_string(&file).is_ok_and(|text| text.contains("ong1982")));
    // A source put away leaves it too.
    fs::remove_file(root.join("References/quist2020.md")).unwrap();
    pass(1000, cx);
    by_itself("one less", cx, |_| fs::read_to_string(&file).is_ok_and(|text| !text.contains("quist2020")));
    // Another note is none of its business; and off is off.
    fs::remove_file(&file).unwrap();
    write(&root, "Courses.md", "du lait\n");
    pass(1000, cx);
    pass(6000, cx);
    assert!(!file.exists());
    settings(&root, r#"{"exportPath": "library.json", "autoExport": true, "app": {"automations": false}}"#, cx);
    source(&root, "ong1983", "Orality", "Walter Ong", 1983);
    pass(1000, cx);
    pass(6000, cx);
    assert!(!file.exists());
}

/// The export ends while a form is filled in: its question waits, and what was typed stays.
#[gpui::test]
fn the_question_of_the_export_leaves_an_open_form_alone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "export-form");
    write(&root, "library.json", r#"[{"id": "zotero"}]"#);
    settings(&root, r#"{"exportPath": "library.json"}"#, cx);
    let held = super::undo::hold(&shell, cx);
    act(ExportBibliography, cx);
    shell.update_in(cx, |s, window, cx| s.new_reference("", "", window, cx));
    settle(cx);
    let form = shell.read_with(cx, |s, _| s.dialog_of::<NewReference>()).unwrap().entity_id();
    let theirs = "Bibliographie non exportée : library.json est peut-être le fichier d'un autre programme";
    held.send(()).unwrap();
    said(&shell, Tone::Failed, theirs, cx);
    assert!(shell.read_with(cx, |s, _| s.shows_dialog(form)), "the form went");
    // Its button, pressed over the form, changes nothing to it.
    click("toast-offer", cx);
    said(&shell, Tone::Failed, theirs, cx);
    assert!(shell.read_with(cx, |s, _| s.shows_dialog(form)), "the form went");
    // The form closed, it asks.
    shell.update_in(cx, |s, window, cx| s.close_dialog(window, cx));
    click("toast-offer", cx);
    until("the question", cx, |cx| cx.debug_bounds("dialog-ask").is_some());
}

/// The bibliography comes while a card is being written: the card stays open, and is written in its own place.
#[gpui::test]
fn a_bibliography_leaves_the_card_being_written_alone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = library(cx, "copy-board");
    let board = "---\nkanban: true\n---\n# Projet\n\n## Un\n\n- [ ] a\n- [ ] Vu [@vendel1998]\n";
    write(&root, "Projet.md", board);
    pass(1000, cx);
    open(&shell, &root, "Projet.md", cx);
    let note = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    shell.update_in(cx, |s, window, cx| s.board_write(crate::views::kanban::Slot::Card(0, 0), window, cx));
    settle(cx);
    cx.simulate_input("h");
    act(InsertBibliography, cx);
    until("the bibliography", cx, |cx| note(cx) != board);
    let written = note(cx);
    assert!(written.starts_with(board) && written.contains("## Bibliographie\n"), "{written}");
    cx.simulate_input("!");
    cx.simulate_keystrokes("enter");
    assert_eq!(note(cx), written.replace("- [ ] a\n", "- [ ] ah!\n"));
}
