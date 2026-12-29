//! Importing a file that is elsewhere on the computer, chosen in the system's own dialog: it is only read.

use super::*;
use crate::views::library::import::Import;

const BIB: &str = "@book{ong1982, title={Orality and Literacy}, author={Ong, Walter}, year={1982}}\n";

fn act(action: impl gpui::Action, cx: &mut Cx) {
    cx.update(|window, cx| window.dispatch_action(Box::new(action), cx));
    settle(cx);
}

/// The button, then this file in the system's dialog.
fn choose(file: Option<PathBuf>, cx: &mut Cx) {
    click("import-choose", cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|asked| {
        assert!(asked.files && !asked.directories && !asked.multiple);
        file.map(|file| vec![file])
    });
    settle(cx);
}

fn shows(selector: &'static str, cx: &mut Cx) {
    until(selector, cx, |cx| cx.debug_bounds(selector).is_some());
}

fn step(shell: &Entity<Shell>, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, cx| format!("{:?}", s.dialog_of::<Import>().unwrap().read(cx).step))
}

#[gpui::test]
fn a_file_of_another_folder_is_imported_and_only_read(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "import-outside");
    let downloads = TempDir::new("import-downloads");
    write(&downloads, "Mes références.bib", BIB);
    let file = downloads.join("Mes références.bib");
    let when = fs::metadata(&file).unwrap().modified().unwrap();
    write(&root, "refs.bib", "@book{quist2020, title={Quiet Harbours}, year={2020}}\n");
    watch(cx);
    act(ImportFile, cx);
    shows("import-file-0", cx);
    // Given up in the system's dialog: nothing changed.
    choose(None, cx);
    assert!(cx.debug_bounds("import-chosen").is_none());
    choose(Some(file.clone()), cx);
    shows("import-chosen", cx);
    assert!(cx.debug_bounds("import-file-0").is_none(), "the files of the vault are no longer asked about");
    click("dialog-confirm", cx);
    shows("import-preview", cx);
    click("dialog-confirm", cx);
    message(&shell, Tone::Done, "1 créée", cx);
    let made = fs::read_to_string(root.join("References/ong1982.md")).unwrap();
    assert!(made.contains("Orality and Literacy"), "{made}");
    // The report names the file, not where it was: the vault goes to other computers.
    settle(cx);
    let report = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    assert!(report.contains("From `Mes références.bib`"), "{report}");
    let kept = fs::read_to_string(root.join(::library::settings::SETTINGS_PATH)).unwrap();
    assert!(!kept.contains("références.bib") && !kept.contains("import-downloads"), "{kept}");
    // Where it was, as it was, and not in the vault.
    assert_eq!(fs::read_to_string(&file).unwrap(), BIB);
    assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), when);
    assert_eq!(fs::read_dir(&*downloads).unwrap().count(), 1);
    assert!(files(&root).iter().all(|f| !f.ends_with("Mes références.bib")));
}

/// A name typed after all is that of a file of the vault; a file of the vault chosen in the dialog is typed for you.
#[gpui::test]
fn a_name_typed_takes_the_place_of_the_chosen_file(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "import-either");
    let downloads = TempDir::new("import-either-downloads");
    write(&downloads, "ailleurs.bib", BIB);
    write(&root, "Bib/refs.bib", "@book{quist2020, title={Quiet Harbours}, year={2020}}\n");
    watch(cx);
    act(ImportFile, cx);
    choose(Some(downloads.join("ailleurs.bib")), cx);
    shows("import-chosen", cx);
    let typed = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.dialog_of::<Import>().unwrap().read(cx).typed_file(cx));
    assert_eq!(typed(cx), "");
    cx.simulate_input("refs");
    settle(cx);
    assert!(cx.debug_bounds("import-chosen").is_none());
    shows("import-file-0", cx);
    choose(Some(root.join("Bib/refs.bib")), cx);
    assert_eq!(typed(cx), "Bib/refs.bib");
    assert!(cx.debug_bounds("import-chosen").is_none());
    cx.simulate_keystrokes("enter");
    shows("import-preview", cx);
}

/// What cannot be read, or is of no known kind, says so in the window, and another file can be chosen.
#[gpui::test]
fn a_chosen_file_that_cannot_be_used_says_why(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "import-refused");
    let downloads = TempDir::new("import-refused-downloads");
    write(&downloads, "photo.jpg", "\u{1}\u{2}rien de tel");
    write(&downloads, "refs.bib", BIB);
    let zotero = r#"{"items":[{"itemType":"book","key":"ABCD2345","title":"Ports"}]}"#;
    write(&downloads, "zotero.json", zotero);
    act(ImportFile, cx);
    for (name, why) in [
        ("photo.jpg", "photo.jpg n'est ni du CSL-JSON, ni du BibTeX, ni du RIS"),
        ("parti.bib", "parti.bib n'a pas pu être lu : introuvable"),
        ("zotero.json", "Utilisez l'import depuis Zotero"),
    ] {
        choose(Some(downloads.join(name)), cx);
        cx.simulate_keystrokes("enter");
        until(why, cx, |cx| step(&shell, cx).contains(why));
    }
    // The other window has it already chosen.
    click("import-other", cx);
    shows("import-chosen", cx);
    click("dialog-confirm", cx);
    shows("import-preview", cx);
    click("import-back", cx);
    choose(Some(downloads.join("refs.bib")), cx);
    click("dialog-confirm", cx);
    until("not of Zotero", cx, |cx| step(&shell, cx).contains("refs.bib n'est pas un export Better BibTeX JSON"));
}
