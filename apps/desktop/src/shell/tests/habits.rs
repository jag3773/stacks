//! The Obsidian settings of a vault: read, followed, never written.

use super::*;

const APP: &str = r#"{"attachmentFolderPath": "files", "newFileLocation": "folder", "newFileFolderPath": "Inbox",
    "userIgnoreFilters": ["Archive/"], "useMarkdownLinks": false, "newLinkFormat": "absolute"}"#;
const DAILY: &str = r#"{"folder": "Journal", "format": "YYYY/YYYY-MM-DD", "template": "Models/Day"}"#;

fn read(path: PathBuf) -> String {
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[gpui::test]
fn a_vault_of_obsidian_keeps_its_habits(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "habits");
    for dir in [".obsidian", "Models", "Archive", "d"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join(".obsidian/app.json"), APP).unwrap();
    fs::write(root.join(".obsidian/daily-notes.json"), DAILY).unwrap();
    fs::write(root.join(".obsidian/templates.json"), r#"{"folder": "Models"}"#).unwrap();
    fs::write(root.join("Models/Day.md"), "# {{title}}\n\n{{date:D MMMM}} {{cursor}}\n").unwrap();
    fs::write(root.join("Archive/Old.md"), "# Old\n\nneedle\n").unwrap();
    fs::write(root.join("d/Plan.md"), "# Plan\n\nneedle\n\n").unwrap();
    shell.update(cx, |s, cx| {
        s.load_habits(&root, cx);
        s.rescan(cx);
    });
    settle(cx);

    // The note of the day, in its folder and from its template; the calendar and `@` agree.
    let (year, month, day) = today();
    let date = format!("{year:04}-{month:02}-{day:02}");
    let file = root.join(format!("Journal/{year:04}/{date}.md"));
    cx.dispatch_action(crate::actions::Today);
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(file.clone()));
    let (_, french) = logic::dates::MONTHS[month as usize - 1];
    assert_eq!(read(file.clone()), format!("# {date}\n\n{day} {french} \n"));
    assert_eq!(shell.read_with(cx, |s, _| s.day_note(today())), Some(file));
    assert!(!root.join(format!("{date}.md")).exists());

    // A new note, and one that a link names without a folder.
    shell.update_in(cx, |s, window, cx| s.follow(&Link::Wiki("Later".into()), window, cx));
    settle(cx);
    assert!(root.join("Inbox/Later.md").exists());
    cx.dispatch_action(crate::actions::NewNote);
    cx.simulate_input("# Idea");
    shell.update(cx, |s, cx| s.flush(cx));
    assert!(root.join("Inbox/Idea.md").exists());

    // Links with their path, in the editor and for a dropped file, which goes to its folder.
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("d/Plan.md"), window, cx);
        s.pane().editor.update(cx, |e, cx| e.jump(e.text().len(), false, cx));
    });
    settle(cx);
    cx.simulate_input("[[lat");
    cx.simulate_keystrokes("enter");
    let outside = platform::scratch::TempDir::new("habits-drop");
    fs::write(outside.join("scan.pdf"), "x").unwrap();
    shell.update(cx, |s, cx| {
        let (at, version) = (s.pane().editor.read(cx).text().len(), s.pane().editor.read(cx).revision());
        s.drop_paths(
            vec![outside.join("scan.pdf")],
            crate::shell::drops::Aim::Note { pane: s.active, at, version },
            cx,
        );
    });
    settle(cx);
    let text = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    assert!(text.contains("[[Inbox/Later|Later]]") && text.contains("[[files/scan.pdf|scan.pdf]]"), "{text}");
    assert!(root.join("files/scan.pdf").exists());

    // « New note here » on a folder of the tree is filed in that folder, whatever the vault says.
    let here = root.join("Archive");
    shell.update_in(cx, |s, window, cx| s.menu_do(crate::views::nav::Do::NewNote, Some(here.clone()), window, cx));
    cx.simulate_input("# Kept here");
    cx.executor().advance_clock(SAVED);
    settle(cx);
    assert!(here.join("Kept here.md").exists(), "{:?}", files(&root));

    // What the vault leaves out is not searched, and still opens.
    assert!(
        shell.read_with(cx, |s, _| s.excluded(&root.join("Archive/Old.md")) && !s.excluded(&root.join("d/Plan.md")))
    );
    // Nothing was written there.
    assert_eq!(
        (read(root.join(".obsidian/app.json")), read(root.join(".obsidian/daily-notes.json"))),
        (APP.into(), DAILY.into())
    );
    assert_eq!(fs::read_dir(root.join(".obsidian")).unwrap().count(), 3);
    assert_eq!(shell.read_with(cx, |s, _| s.templates()), [root.join("Models/Day.md")]);
}

#[gpui::test]
fn a_vault_that_says_nothing_works_as_before(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "habits-none");
    cx.dispatch_action(crate::actions::Today);
    settle(cx);
    assert!(root.join(format!("{}.md", date_name(today()))).exists());
    shell.read_with(cx, |s, _| {
        assert_eq!(s.attachment_dir(&root.join("d")), root.join("d"));
        assert_eq!(s.link_to(&root.join("d/a.png"), &root, true), "![[a.png]]");
        assert_eq!((s.new_note_dir(), s.new_notes_said()), (None, None));
    });
}
