//! A batch in a big vault: what the window does for it.

use super::*;
use indexing::Found;

fn note(root: &Path, n: usize, at: u64) -> Note {
    let when = SystemTime::UNIX_EPOCH + Duration::from_secs(at);
    let path = root.join(format!("Dossier {}/Une note assez longue {n}.md", n % 50));
    Note::from_text(vault::stem(&path), path, when, "[[Ailleurs]]".into(), false).light()
}

/// The notes a job wrote take their place, whatever their number; one that is gone leaves.
#[gpui::test]
fn the_list_follows_many_notes_at_once(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "size-order");
    shell.update(cx, |s, cx| {
        s.replace_notes((0..10).map(|n| note(&root, n, 100 - n as u64)).collect(), true);
        let row = |n: usize, at: Option<u64>| (note(&root, n, 0).path, at.map(|at| (note(&root, n, at), None)));
        let rows = vec![row(7, Some(200)), row(3, None), row(9, Some(300)), row(5, Some(1)), row(12, Some(99))];
        s.found(Found::Notes(rows), None, 0, cx);
        let names: Vec<_> = s.notes.iter().map(|note| note.name.rsplit(' ').next().unwrap().to_string()).collect();
        assert_eq!(names, ["9", "7", "0", "12", "1", "2", "4", "6", "8", "5"]);
    });
}

/// A job that writes the text of notes leaves the panel as it is: its rows are made again for a name only.
#[gpui::test]
fn the_panel_is_made_again_for_a_name_only(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "size-panel");
    for name in ["a", "b", "c"] {
        write(&root, &format!("{name}.md"), "Lu.\n");
    }
    watch(cx);
    let tree = |cx: &mut Cx| {
        settle(cx);
        shell.read_with(cx, |s, _| {
            (s.nav.rows_from(), s.nav.rows().iter().map(|row| row.name.clone()).collect::<Vec<_>>())
        })
    };
    let before = tree(cx);
    assert_eq!(before.1, ["a", "b", "c"]);
    write(&root, "a.md", "---\nstatus: reading\n---\nLu et relu.\n");
    watch(cx);
    assert!(shell.read_with(cx, |s, _| s.notes[0].name == "a"), "the note was read again");
    assert_eq!(tree(cx), before);
    // Nor does a note typed in, once it is the most recent: the links beside it would lose their place.
    shell.update_in(cx, |s, window, cx| {
        s.load_note(&root.join("a.md"), cx);
        s.show_nav(Mode::Links, false, window, cx);
        window.focus(&s.pane().editor.focus_handle(cx), cx);
    });
    settle(cx);
    let mut typed = |text: &str| {
        cx.simulate_input(text);
        shell.update(cx, |s, cx| s.flush(cx));
        watch(cx);
        tree(cx).0
    };
    let once = typed("une fois ");
    assert_eq!(typed("deux fois "), once);
    shell.update_in(cx, |s, window, cx| s.show_nav(Mode::Tree, false, window, cx));
    write(&root, "d.md", "Lu.\n");
    fs::remove_file(root.join("b.md")).unwrap();
    watch(cx);
    assert_eq!(tree(cx).1, ["a", "c", "d"]);
    // The most recent first: this one follows the order.
    shell.update_in(cx, |s, window, cx| s.show_nav(Mode::Recent, false, window, cx));
    write(&root, "c.md", "Relu.\n");
    watch(cx);
    assert_eq!(tree(cx).1[0], "c");
}

/// What the app itself trashes, renames or makes is in the panel at once, or out of it.
#[gpui::test]
fn the_panel_follows_what_the_app_does(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "size-own");
    for name in ["a.md", "b.md", "c.pdf"] {
        write(&root, name, "Lu.");
    }
    watch(cx);
    let tree = |cx: &mut Cx| {
        settle(cx);
        shell.read_with(cx, |s, _| s.nav.rows().iter().map(|row| row.name.clone()).collect::<Vec<_>>().join(" "))
    };
    assert_eq!(tree(cx), "a b c.pdf");
    shell.update(cx, |s, cx| s.trash(&root, &root.join("a.md"), cx));
    assert_eq!(tree(cx), "b c.pdf");
    shell.update(cx, |s, cx| s.trash(&root, &root.join("c.pdf"), cx));
    assert_eq!(tree(cx), "b");
    for (from, to) in [("b", "d"), ("d", "e")] {
        let [from, now] = [from, to].map(|name| root.join(format!("{name}.md")));
        fs::rename(&from, &now).unwrap();
        shell.update(cx, |s, cx| s.relocate(&from, &now, true, cx));
        assert_eq!(tree(cx), to);
    }
    write(&root, "Liste.base", "views:\n  - type: table\n    name: Tout\n");
    shell.update_in(cx, |s, window, cx| s.show_new_file(root.join("Liste.base"), window, cx));
    assert_eq!(tree(cx), "e Liste.base");
}

/// `cargo test --release --locked batch_followed -- --ignored --nocapture`: 500 notes written, of 21,000.
#[gpui::test]
#[ignore]
fn batch_followed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "size-bench");
    shell.update(cx, |s, cx| {
        s.replace_notes((0..21_000).map(|n| note(&root, n, 100_000 - n as u64)).collect(), true);
        let row = |n: usize| (note(&root, n * 40, 0).path, Some((note(&root, n * 40, 200_000 + n as u64), None)));
        let rows: Vec<_> = (0..500).map(row).collect();
        let begin = Instant::now();
        s.found(Found::Notes(rows), None, 0, cx);
        let took = begin.elapsed();
        println!("the lists follow 500 notes of 21,000: {took:?}");
        assert!(took < Duration::from_millis(100), "{took:?}");
    });
}
