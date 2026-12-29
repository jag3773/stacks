//! Following a link to a note that does not exist, and bringing one back from the trash.

use super::*;

fn follow(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext, link: &str) -> Option<PathBuf> {
    shell.update_in(cx, |s, window, cx| s.follow(&Link::Wiki(link.into()), window, cx));
    settle(cx);
    shell.read_with(cx, |s, _| s.pane().path.clone())
}

#[gpui::test]
fn a_missing_note_is_created_in_the_folder_of_its_link(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "missing");
    fs::create_dir_all(root.join("Ideas")).unwrap();
    fs::create_dir_all(root.join("d")).unwrap();
    fs::write(root.join("d/Plan.md"), "# Plan\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    let plan = root.join("d/Plan.md");
    let from_plan = |cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.open(&plan, window, cx));
    };
    // In the folder, whatever the case it is written in; a new folder is made; `./` is the folder of the note.
    for (link, wanted) in [
        ("ideas/Otto", "Ideas/Otto.md"),
        ("New/Deep/Inga", "New/Deep/Inga.md"),
        ("./Beside", "d/Beside.md"),
        ("Alone", "Alone.md"),
    ] {
        from_plan(cx);
        assert_eq!(follow(&shell, cx, link), Some(root.join(wanted)), "{link}");
        let title = wanted.rsplit('/').next().unwrap().trim_end_matches(".md");
        assert_eq!(fs::read_to_string(root.join(wanted)).unwrap(), format!("# {title}\n\n"));
    }
    assert!(!root.join("ideas").exists() || cfg!(any(windows, target_os = "macos")));
    // A link that leads out of the vault makes nothing.
    from_plan(cx);
    assert_eq!(follow(&shell, cx, "../../out"), Some(plan.clone()));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Ce lien ne nomme aucune note")));
}

#[gpui::test]
fn a_note_the_lists_do_not_know_yet_is_opened_and_not_made_twice(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "missing-known");
    fs::create_dir_all(root.join("Refs")).unwrap();
    // Written by another program: the index is told, the lists of the window are not.
    fs::write(root.join("Refs/Clark.md"), "# Clark\n").unwrap();
    shell.update(cx, |s, _| {
        let index = s.indexing.index.clone().unwrap();
        let path = index.vault().relative(&root.join("Refs/Clark.md")).unwrap();
        index.write(|index| index.apply(&[path])).unwrap();
        s.notes.clear();
    });
    assert_eq!(follow(&shell, cx, "clark"), Some(root.join("Refs/Clark.md")));
    // Not even indexed: its file is found in the folder of the link.
    fs::write(root.join("Refs/Bush.md"), "# Bush\n").unwrap();
    shell.update(cx, |s, _| s.notes.clear());
    assert_eq!(follow(&shell, cx, "Refs/bush"), Some(root.join("Refs/Bush.md")));
    assert!(!root.join("clark.md").exists());
}

#[gpui::test]
fn a_note_comes_back_from_the_trash_to_its_folder(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "trash-folder");
    fs::create_dir_all(root.join("d/e")).unwrap();
    fs::write(root.join("d/e/Lost.md"), "# Lost\n").unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.trash(&root, &root.join("d/e/Lost.md"), cx);
    });
    settle(cx);
    fs::remove_dir_all(root.join("d")).unwrap();
    shell.update_in(cx, |s, window, cx| s.open_trash(window, cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(fs::read_to_string(root.join("d/e/Lost.md")).unwrap(), "# Lost\n");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "d/e/Lost.md")));
    assert!(shell.read_with(cx, |s, _| s.notes.iter().any(|note| note.path == root.join("d/e/Lost.md"))));
}

#[gpui::test]
fn a_file_that_is_not_there_does_not_become_a_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "missing-file");
    let alpha = root.join("Alpha.md");
    fs::write(&alpha, "---\nattachments: [\"[[gone.pdf]]\"]\n---\n# Alpha\n![[lost.png]] [[Absente]]\n").unwrap();
    // A note may have such a name: it still opens.
    fs::write(root.join("notes.txt.md"), "# Notes\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    let before = fs::read_dir(&*root).unwrap().count();
    for link in ["gone.pdf", "lost.png", "New/Table.CSV", "gone.pdf#page=3"] {
        shell.update_in(cx, |s, window, cx| s.open(&alpha, window, cx));
        assert_eq!(follow(&shell, cx, link), Some(alpha.clone()), "{link}");
    }
    assert_eq!(fs::read_dir(&*root).unwrap().count(), before, "a note or a folder was made");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "gone.pdf n'est pas dans le coffre")));
    // The Links panel does not call it a note to write.
    let said = |link| shell.read_with(cx, |_, _| super::super::missing::not_there(link));
    assert_eq!((said("d/gone.pdf"), said("Absente")), ("Fichier introuvable", "Pas encore créée"));
    assert_eq!(follow(&shell, cx, "notes.txt"), Some(root.join("notes.txt.md")));
}
