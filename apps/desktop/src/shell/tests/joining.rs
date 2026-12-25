//! A note split in two, two notes merged into one, and a note drawn at random.

use super::*;

fn written(root: &Path, notes: &[(&str, &str)]) {
    for (name, text) in notes {
        fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
        fs::write(root.join(name), text).unwrap();
    }
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap()
}

#[gpui::test]
fn the_selection_or_the_rest_becomes_a_note_with_a_link_in_its_place(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "split");
    written(&root, &[("d/Plan.md", "# Plan\n\nOne\n\n## Second part\n\ntext\n\nlast words\n"), ("Taken.md", "x")]);
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("d/Plan.md"), window, cx);
        s.pane().editor.update(cx, |e, cx| e.jump(e.text().find("last").unwrap(), false, cx));
    });
    // From the cursor to the end; a name already used anywhere in the vault is refused, and nothing moves.
    cx.dispatch_action(crate::actions::SplitNote);
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("taken");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "« taken »")));
    assert!(read(root.join("d/Plan.md")).ends_with("last words\n") && !root.join("d/taken.md").exists());

    cx.dispatch_action(crate::actions::SplitNote);
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("End");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(read(root.join("d/End.md")), "# End\n\nlast words\n");
    assert_eq!(read(root.join("d/Plan.md")), "# Plan\n\nOne\n\n## Second part\n\ntext\n\n[[End]]\n");

    // A selection that starts with a heading: the heading is the name proposed, and stays the title.
    shell.update(cx, |s, cx| {
        s.pane().editor.update(cx, |e, cx| {
            let text = e.text().to_string();
            e.select_part(text.find("## Second").unwrap()..text.find("[[End").unwrap(), cx);
        })
    });
    cx.dispatch_action(crate::actions::SplitNote);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(read(root.join("d/Second part.md")), "## Second part\n\ntext\n");
    assert_eq!(read(root.join("d/Plan.md")), "# Plan\n\nOne\n\n[[Second part]]\n\n[[End]]\n");
    // One undo step brings the text back; the new note stays.
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.undo(cx)));
    assert!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().contains("## Second part\n\ntext\n\n[[End]]")));
    assert!(root.join("d/Second part.md").exists());
}

#[gpui::test]
fn a_note_goes_into_another_and_comes_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "merge");
    let before = [
        ("Old.md", "---\ntags: a\n---\n# Old\n\nold text\n"),
        ("Host.md", "# Host\n\nhost text\n"),
        ("Else.md", "see [[Old]] and [[old#Part|x]]\n"),
    ];
    written(&root, &before);
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Old.md"), window, cx));
    let tabs = shell.read_with(cx, |s, _| s.panes.len());
    cx.dispatch_action(crate::actions::MergeNote);
    cx.simulate_input("host");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(read(root.join("Host.md")), "# Host\n\nhost text\n\n# Old\n\nold text\n");
    assert_eq!(read(root.join("Else.md")), "see [[Host]] and [[Host#Part|x]]\n");
    assert!(!root.join("Old.md").exists() && root.join(".trash/Old.md").exists());
    shell.read_with(cx, |s, cx| {
        assert_eq!(s.pane().path, Some(root.join("Host.md")), "the tab shows the note it went into");
        assert_eq!(s.panes.len(), tabs);
        assert!(s.pane().editor.read(cx).text().ends_with("old text\n"));
        assert!(s.told(Tone::Done, "« Old » fusionnée dans « Host »"), "{:?}", s.toasts.last().map(|t| &t.text));
        assert!(s.notes.iter().all(|note| note.name != "Old"));
    });
    // Undone from its message, or from the keyboard once the message is gone.
    let at = cx.debug_bounds("toast-undo").expect("the message offers to undo").center();
    cx.simulate_click(at, gpui::Modifiers::default());
    settle(cx);
    for (name, text) in before {
        assert_eq!(read(root.join(name)), text, "{name}");
    }
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "« Old »")));
    cx.dispatch_action(crate::actions::UndoMerge);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Aucune fusion")));
}

#[gpui::test]
fn a_random_note_is_another_one_and_never_a_template(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "random");
    written(&root, &[("A.md", "a"), ("B.md", "b"), ("Templates/T.md", "t"), ("Empty.md", "")]);
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    for _ in 0..12 {
        let before = shell.read_with(cx, |s, _| s.pane().path.clone());
        cx.dispatch_action(crate::actions::RandomNote);
        let after = shell.read_with(cx, |s, _| s.pane().path.clone());
        assert!(after.is_some() && after != before);
        let name = vault::stem(&after.unwrap());
        assert!(name != "T" && name != "Empty", "{name}");
    }
}
