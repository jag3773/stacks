use super::*;
use crate::views::sheet::summary;

pub(super) fn window<'a>(
    cx: &'a mut TestAppContext,
    tag: &str,
    files: &[(&str, &[u8])],
) -> (TempDir, Entity<Shell>, &'a mut gpui::VisualTestContext, platform::config::Isolated) {
    let root = TempDir::new(&format!("table-open-{tag}"));
    let config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    fs::write(root.join("Note.md"), "# Note\n\n[table](data.csv)\n").unwrap();
    for (name, bytes) in files {
        fs::write(root.join(name), bytes).unwrap();
    }
    let note = root.join("Note.md");
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut shell = Shell::new(Some(root.clone()), vec![note], window, cx);
        shell.client = true;
        shell
    });
    cx.run_until_parked();
    (root, shell, cx, config)
}

pub(super) fn frames(cx: &mut gpui::VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

pub(super) fn open(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext, root: &Path, name: &str) {
    let (notes, dirs, images) = vault::rescan(root, &[]);
    shell.update(cx, |s, cx| {
        s.sync(notes, dirs, images, cx);
        s.open_note(&root.join(name), cx);
    });
    frames(cx);
}

fn shown(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| s.shown_sheet().is_some())
}

/// A CSV with nothing in it opens in the table view like any other: an empty grid to write in.
#[gpui::test]
fn an_empty_csv_opens_as_a_table(cx: &mut TestAppContext) {
    let files: [(&str, &[u8]); 5] = [
        ("zero.csv", b""),
        ("newline.csv", b"\n"),
        ("header.csv", b"a,b,c\n"),
        ("bom.csv", b"\xff\xfe"),
        ("bom8.csv", b"\xef\xbb\xbf"),
    ];
    let (root, shell, cx, _config) = window(cx, "empty", &files);
    for (name, _) in files {
        open(&shell, cx, &root, name);
        assert!(shown(&shell, cx), "{name} is not shown as a table");
        let (rows, cols) = shell.read_with(cx, |s, cx| {
            let sheet = s.shown_sheet().unwrap();
            let table = sheet.read(cx).table();
            (table.rows(), table.cols())
        });
        assert!(rows >= 1, "{name}: {rows} x {cols}");
        // What the head says: an empty file has no row and no column.
        let got = shell.read_with(cx, |s, cx| s.shown_sheet().unwrap().read(cx).summary_text());
        // A lone newline is one empty record: one row, one (empty) column, as the parser reads it.
        let want = match name {
            "header.csv" => summary(1, 3),
            "newline.csv" => summary(1, 1),
            _ => summary(0, 0),
        };
        assert_eq!(got, want, "{name}");
        assert!(shell.read_with(cx, |s, _| s.toasts.is_empty()), "{name}: a message is left");
    }
    // Emptied from outside while open: the table stays, empty.
    fs::write(root.join("header.csv"), b"x,y\n1,2\n").unwrap();
    open(&shell, cx, &root, "header.csv");
    fs::write(root.join("header.csv"), b"").unwrap();
    shell.update(cx, |s, cx| s.shown_sheet().unwrap().update(cx, |sheet, cx| sheet.reload_if_changed(cx)));
    frames(cx);
    assert!(shown(&shell, cx), "emptied from outside: the table is gone");
}

/// A table opened while the note's editor has the focus stays on screen, whatever the way in.
#[gpui::test]
fn a_table_opened_from_the_editor_stays(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = window(cx, "focus", &[("data.csv", b"a,b\n1,2\n")]);
    let focus_editor = |cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
        frames(cx);
    };
    for how in ["open_note", "palette", "link"] {
        shell.update(cx, |s, cx| s.open_note(&root.join("Note.md"), cx));
        focus_editor(cx);
        assert!(!shown(&shell, cx));
        match how {
            "open_note" => open(&shell, cx, &root, "data.csv"),
            "palette" => {
                cx.simulate_keystrokes("secondary-p");
                cx.simulate_input("data.csv");
                cx.simulate_keystrokes("enter");
                frames(cx);
            }
            _ => {
                shell.update_in(cx, |s, window, cx| s.follow(&markdown::Link::Wiki("data.csv".into()), window, cx));
                frames(cx);
            }
        }
        assert!(shown(&shell, cx), "{how}: the note replaced the table at the next frame");
        // Typing goes to the table.
        cx.simulate_keystrokes("x enter");
        frames(cx);
        let text = shell.read_with(cx, |s, cx| s.shown_sheet().unwrap().read(cx).table().row(0).join("|"));
        assert!(text.contains('x'), "{how}: typing did not reach the table: {text}");
        assert!(!fs::read_to_string(root.join("Note.md")).unwrap().contains('x'), "{how}: typing went to the note");
    }
}

/// With two panes, a table opened in the second one while its editor has the focus stays there, and the
/// first pane keeps its note.
#[gpui::test]
fn a_table_opened_in_the_second_pane_stays(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = window(cx, "two", &[("data.csv", b"a,b\n1,2\n"), ("Other.md", b"# Other\n")]);
    cx.simulate_keystrokes("secondary-\\");
    cx.simulate_input("Other");
    cx.simulate_keystrokes("enter");
    frames(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.active), 1);
    shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
    frames(cx);
    open(&shell, cx, &root, "data.csv");
    shell.update(cx, |s, cx| s.open_note(&root.join("data.csv"), cx));
    frames(cx);
    assert!(shown(&shell, cx), "the note replaced the table in the second pane");
    assert_eq!(shell.read_with(cx, |s, _| s.active), 1);
    assert!(shell.read_with(cx, |s, _| s.panes[0].sheet().is_none()
        && s.panes[0].path.as_deref() == Some(root.join("Note.md").as_path())));
    cx.simulate_keystrokes("x enter");
    frames(cx);
    assert!(shell.read_with(cx, |s, cx| s.shown_sheet().unwrap().read(cx).table().row(0).join("|").contains('x')));
}

/// An input method composes in a grid cell and in the palette's field: each step replaces the previous
/// one and stays marked until it is committed; the first step of a cell that is only selected begins its
/// edit (and replaces its content, as typing does).
#[gpui::test]
fn an_input_method_composes_in_a_cell_and_in_the_palette(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let (root, shell, cx, _config) = window(cx, "ime", &[("data.csv", b"x,y\n1,2\n")]);
    open(&shell, cx, &root, "data.csv");
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap());
    let text = |cx: &mut gpui::VisualTestContext| sheet.read_with(cx, |s, _| s.edit_text().map(str::to_string));
    let marked = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| sheet.update(cx, |s, cx| s.marked_text_range(window, cx)))
    };
    let compose = |cx: &mut gpui::VisualTestContext, range: Option<std::ops::Range<usize>>, s: &str| {
        cx.update(|window, cx| {
            sheet.update(cx, |sh, cx| sh.replace_and_mark_text_in_range(range, s, None, window, cx))
        });
    };
    // Control characters begin nothing; a composition does.
    cx.update(|window, cx| sheet.update(cx, |s, cx| s.replace_text_in_range(None, "\n", window, cx)));
    assert_eq!(text(cx), None);
    compose(cx, None, "k");
    compose(cx, None, "か");
    assert_eq!((text(cx).as_deref(), marked(cx)), (Some("か"), Some(0..1)));
    compose(cx, Some(0..1), "かん");
    assert_eq!((text(cx).as_deref(), marked(cx)), (Some("かん"), Some(0..2)));
    cx.update(|window, cx| sheet.update(cx, |s, cx| s.replace_text_in_range(Some(0..2), "漢", window, cx)));
    assert_eq!((text(cx).as_deref(), marked(cx)), (Some("漢"), None));
    // Given up: the empty step ends the composition and leaves what came before.
    compose(cx, None, "a");
    compose(cx, Some(1..2), "");
    assert_eq!((text(cx).as_deref(), marked(cx)), (Some("漢"), None));

    cx.simulate_keystrokes("escape secondary-p");
    let palette = shell.read_with(cx, |s, _| s.palette.clone().unwrap());
    let typed = |cx: &mut gpui::VisualTestContext| palette.read_with(cx, |p, _| p.typed_text().to_string());
    cx.update(|window, cx| palette.update(cx, |p, cx| p.replace_and_mark_text_in_range(None, "に", None, window, cx)));
    cx.update(|window, cx| {
        palette.update(cx, |p, cx| p.replace_and_mark_text_in_range(None, "にほ", None, window, cx))
    });
    assert_eq!(
        (typed(cx), cx.update(|window, cx| palette.update(cx, |p, cx| p.marked_text_range(window, cx)))),
        ("にほ".to_string(), Some(0..2))
    );
    cx.update(|window, cx| palette.update(cx, |p, cx| p.replace_text_in_range(None, "日本", window, cx)));
    assert_eq!(typed(cx), "日本");
}

/// Types `text` in the cell the table opens on, and saves.
fn write_first_cell(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext, text: &str) {
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap().clone());
    sheet.update_in(cx, |s, window, cx| window.focus(&s.focus_handle(cx), cx));
    cx.simulate_input(text);
    cx.simulate_keystrokes("enter");
    sheet.update(cx, |s, cx| assert!(s.flush(cx)));
}

/// Another program writes an open UTF-8 table again in Windows-1252: a cell edited then loses no accent elsewhere,
/// even when the way to read the table had been chosen.
#[gpui::test]
fn a_table_written_again_in_another_encoding_keeps_its_accents(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = window(cx, "encoding", &[("data.csv", "nom,ville\nRené,X\n".as_bytes())]);
    open(&shell, cx, &root, "data.csv");
    for chosen in [false, true] {
        fs::write(root.join("data.csv"), "nom,ville\nRené,X\n").unwrap();
        shell.update(cx, |s, cx| s.reread_panes(cx));
        let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap().clone());
        if chosen {
            sheet.update(cx, |s, cx| s.reformat(Some(s.format()), cx));
        }
        fs::write(root.join("data.csv"), b"nom,ville\nRen\xe9,Orl\xe9ans\nZo\xeb,X\n").unwrap();
        // The app's own way: the vault was looked at again.
        shell.update(cx, |s, cx| s.reread_panes(cx));
        frames(cx);
        sheet.update(cx, |s, cx| s.set_view((0, 0), (0., 0.), cx));
        write_first_cell(&shell, cx, "Y");
        assert_eq!(fs::read(root.join("data.csv")).unwrap(), b"Y,ville\nRen\xe9,Orl\xe9ans\nZo\xeb,X\n", "{chosen}");
    }
}

/// An encoding that cannot say what the file holds shows the table, and lets nothing be written.
#[gpui::test]
fn an_encoding_that_loses_characters_only_reads(cx: &mut TestAppContext) {
    let bytes = b"nom,ville\nZo\xeb,X\n";
    let (root, shell, cx, _config) = window(cx, "lossy", &[("data.csv", bytes)]);
    open(&shell, cx, &root, "data.csv");
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap().clone());
    let utf8 = |s: &crate::views::sheet::Sheet| table::Format { encoding: table::Encoding::Utf8, ..s.format() };
    sheet.update(cx, |s, cx| s.reformat(Some(utf8(s)), cx));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "ne se modifie pas")));
    write_first_cell(&shell, cx, "Y");
    cx.simulate_keystrokes("up delete");
    sheet.update(cx, |s, cx| assert!(s.flush(cx)));
    assert_eq!(fs::read(root.join("data.csv")).unwrap(), bytes);
    // In the encoding of the file, it is written again.
    sheet.update(cx, |s, cx| s.reformat(None, cx));
    sheet.update(cx, |s, cx| s.set_view((0, 0), (0., 0.), cx));
    write_first_cell(&shell, cx, "Y");
    assert_eq!(fs::read(root.join("data.csv")).unwrap(), b"Y,ville\nZo\xeb,X\n");
}
