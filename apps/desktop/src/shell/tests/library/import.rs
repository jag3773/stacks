//! Bringing references in from Zotero or from a file: the preview, the job, its report, and the way back.

use super::cite::source;
use super::*;
use crate::views::library::import::Import;

const BIB: &str = "@book{quist2020, title={Quiet Harbours}, author={Quist, Ada}, year={2020}, publisher={Anvil}}\n\
                   @book{ong1982, title={Orality and Literacy}, author={Ong, Walter}, year={1982}}\n";

/// Every file of the vault that is the user's.
fn notes(root: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for folder in ["", "References"] {
        for entry in fs::read_dir(root.join(folder)).unwrap().flatten() {
            if entry.path().extension().is_some_and(|kind| kind == "md") {
                found.push((entry.path(), fs::read_to_string(entry.path()).unwrap()));
            }
        }
    }
    found.sort();
    found
}

fn act(action: impl gpui::Action, cx: &mut Cx) {
    cx.update(|window, cx| window.dispatch_action(Box::new(action), cx));
    settle(cx);
}

fn shows(selector: &'static str, cx: &mut Cx) {
    until(selector, cx, |cx| {
        settle(cx);
        cx.debug_bounds(selector).is_some()
    });
}

#[gpui::test]
fn a_file_is_previewed_imported_and_undone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "import-file");
    source(&root, "quist2020", "Quiet Harbours", "Ada Quist", 2020);
    write(&root, "old.ris", "TY  - BOOK\nER  - \n");
    write(&root, "refs.bib", BIB);
    pass(1000, cx);
    let before = notes(&root);
    act(ImportFile, cx);
    shows("import-file-0", cx);
    // Typed, chosen in the list, then read.
    cx.simulate_input("refs");
    cx.simulate_keystrokes("enter");
    let typed = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.dialog_of::<Import>().unwrap().read(cx).typed_file(cx));
    assert_eq!(typed(cx), "refs.bib");
    cx.simulate_keystrokes("enter");
    shows("import-preview", cx);
    assert_eq!(notes(&root), before, "a preview writes nothing in the notes");
    // Another choice drops it; the choices are kept for the next time.
    click("import-back", cx);
    click("import-wins", cx);
    click("dialog-confirm", cx);
    shows("import-preview", cx);
    cx.simulate_keystrokes("enter");
    until("the import", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "1 note complétée, 1 créée")));
    assert!(fs::read_to_string(root.join("References/quist2020.md")).unwrap().contains("Anvil"));
    let made = fs::read_to_string(root.join("References/ong1982.md")).unwrap();
    assert!(made.contains("Orality and Literacy"), "{made}");
    // Its report is what is shown.
    settle(cx);
    let shown = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    assert!(shown.contains("# BibTeX import"), "{shown}");
    let kept =
        shell.read_with(cx, |s, _| s.library.shelf.as_ref().unwrap().library.settings().bibliography_import.clone());
    assert!(kept.zotero_wins && kept.export_path == "refs.bib");
    // Undone by its command, which asks first.
    act(UndoImport, cx);
    click("dialog-confirm", cx);
    until("the way back", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "Import annulé")));
    let after: Vec<_> =
        notes(&root).into_iter().filter(|(path, _)| before.iter().any(|(was, _)| was == path)).collect();
    assert_eq!(after, before);
    assert!(!root.join("References/ong1982.md").exists());
    pass(1000, cx);
    act(UndoImport, cx);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "pas d'import à annuler")));
}

/// A vault with no file to import says so, lists one as soon as it is saved there, and the two imports lead to each other.
#[gpui::test]
fn a_vault_without_a_file_to_import_says_so(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "import-none");
    act(ImportFile, cx);
    shows("import-none", cx);
    let zotero = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.dialog_of::<Import>().unwrap().read(cx).zotero);
    assert!(!zotero(cx));
    click("import-other", cx);
    assert!(zotero(cx));
    shows("import-none", cx);
    click("import-other", cx);
    assert!(!zotero(cx));
    write(&root, "refs.bib", "@book{ong1982, title={Orality}, year={1982}}\n");
    by_itself("listed", cx, |cx| cx.debug_bounds("import-file-0").is_some());
    assert!(cx.debug_bounds("import-none").is_none());
}

#[gpui::test]
fn a_file_that_cannot_be_read_says_why(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "import-wrong");
    write(&root, "refs.txt", "nothing of the kind\n");
    pass(1000, cx);
    act(ImportFile, cx);
    let step =
        |cx: &mut Cx| shell.read_with(cx, |s, cx| format!("{:?}", s.dialog_of::<Import>().unwrap().read(cx).step));
    cx.simulate_input("absent.bib");
    cx.simulate_keystrokes("enter");
    until("no such file", cx, |cx| step(cx).contains("Aucun fichier à absent.bib dans votre coffre"));
    assert!(step(cx).contains("« Choisir un fichier… »"), "{}", step(cx));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("refs.txt");
    cx.simulate_keystrokes("enter");
    until("another format", cx, |cx| step(cx).contains("n'est ni du CSL-JSON"));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("dialog-import").is_none());
}

#[gpui::test]
fn the_collections_and_tags_of_zotero_follow_their_rules(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "import-zotero");
    let export = include_str!("../../../../../../crates/library/tests/fixtures/importers/zotero.json");
    write(&root, "zotero.json", export);
    pass(1000, cx);
    act(ImportZotero, cx);
    cx.simulate_input("zotero.json");
    click("import-read", cx);
    shows("import-collection-1", cx);
    let names = shell.read_with(cx, |s, cx| s.dialog_of::<Import>().unwrap().read(cx).collections_read());
    assert_eq!(names, ["Climate", "Queued", "Read", "References"]);
    // One becomes the first status, another is dropped, the others are kept.
    click("import-collection-1", cx);
    click("import-rule-2", cx);
    click("import-collection-3", cx);
    click("import-rule-1", cx);
    let rules = shell.read_with(cx, |s, cx| s.dialog_of::<Import>().unwrap().read(cx).rule_lines());
    rules.update_in(cx, |rules, window, cx| window.focus(&gpui::Focusable::focus_handle(rules, cx), cx));
    settle(cx);
    cx.simulate_input("Own = owned: true");
    click("dialog-confirm", cx);
    shows("import-preview", cx);
    cx.simulate_keystrokes("enter");
    until("the import", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "créées")));
    let text = |key: &str| fs::read_to_string(root.join(format!("References/{key}.md"))).unwrap();
    let (talk, book) = (text("acmTalk2021"), text("doeExampleBook2006"));
    assert!(talk.contains("status: queued") && !talk.contains("[[References]]"), "{talk}");
    assert!(book.contains("owned: true") && book.contains("[[Climate]]"), "{book}");
}

#[gpui::test]
fn an_import_stopped_halfway_is_undone_and_what_was_typed_since_stays(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "import-stop");
    let mut bib = String::new();
    for n in 0..150 {
        source(&root, &format!("key{n}"), &format!("Work {n}"), "Ada Quist", 2000);
        bib += &format!(
            "@book{{key{n}, title={{Work {n}}}, author={{Quist, Ada}}, year={{2000}}, publisher={{Anvil}}}}\n"
        );
    }
    write(&root, "refs.bib", &bib);
    pass(1000, cx);
    let before = notes(&root);
    act(ImportFile, cx);
    cx.simulate_input("refs.bib");
    cx.simulate_keystrokes("enter");
    shows("import-preview", cx);
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Import>().unwrap());
    let (plan, choices) = view.read_with(cx, |view, _| view.shown());
    // Stopped once a note is written, as the click on its message does.
    let job = shell.update_in(cx, |s, window, cx| {
        s.close_dialog(window, cx);
        s.run_import(plan, choices, window, cx);
        s.job_under_way().unwrap()
    });
    let (first, had) = (root.join("References/key0.md"), before[0].1.clone());
    assert_eq!(before[0].0, first);
    let stopper = std::thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) && fs::read_to_string(&first).is_ok_and(|now| now == had) {
            std::thread::yield_now();
        }
        job.stop();
    });
    until("its end", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "Import arrêté après")));
    stopper.join().unwrap();
    settle(cx);
    let now = notes(&root);
    let written = before.iter().filter(|note| !now.contains(note)).count();
    assert!((1..150).contains(&written), "{written}");
    let changed = now
        .into_iter()
        .find(|(path, text)| before.iter().any(|(was, had)| was == path && had != text))
        .expect("one was written")
        .0;
    // One is written in since: left as it is, and named.
    shell.update_in(cx, |s, window, cx| s.open(&changed, window, cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("mine");
    shell.update_in(cx, |s, window, cx| s.undo_import(window, cx));
    until("the way back", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "Import annulé")));
    settle(cx);
    assert!(cx.debug_bounds("dialog-report").is_some());
    for (path, had) in &before {
        let now = fs::read_to_string(path).unwrap();
        if *path == changed {
            assert!(now.contains("mine") && now.contains("Anvil"), "{now}");
        } else {
            assert_eq!(&now, had, "{}", path.display());
        }
    }
}
