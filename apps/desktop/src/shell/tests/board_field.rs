use super::*;

type Cx = gpui::VisualTestContext;

const BOARD: &str = "---\nkanban: true\n---\n# Project\n\n## One\n\n- [ ] a\n\n## Two\n\n- [ ] b\n";

struct Open<'a> {
    root: TempDir,
    shell: Entity<Shell>,
    cx: &'a mut Cx,
    _config: platform::config::Isolated,
}

fn board<'a>(cx: &'a mut TestAppContext, name: &str) -> Open<'a> {
    let (root, shell, cx, _config) = start(cx, name);
    fs::write(root.join("Project.md"), BOARD).unwrap();
    fs::write(root.join("Other.md"), "# Other\n").unwrap();
    fs::write(root.join("Image.png"), "").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1600.), px(900.)));
    fold_panel(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Project.md"), window, cx));
    settle(cx);
    Open { root, shell, cx, _config }
}

impl Open<'_> {
    fn click(&mut self, name: &'static str, count: usize) {
        let at = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
        let modifiers = gpui::Modifiers::none();
        for click_count in 1..=count {
            let button = gpui::MouseButton::Left;
            let down = gpui::MouseDownEvent { position: at, modifiers, button, click_count, first_mouse: false };
            self.cx.simulate_event(down);
            self.cx.simulate_event(gpui::MouseUpEvent { position: at, modifiers, button, click_count });
        }
        settle(self.cx);
    }

    fn type_card(&mut self) {
        self.click("card-add-0", 1);
        self.cx.simulate_input("café");
        settle(self.cx);
        assert_eq!(self.text(), BOARD, "nothing is in the note yet");
    }

    fn text(&mut self) -> String {
        self.shell.read_with(self.cx, |s, cx| s.panes[0].editor.read(cx).text().to_string())
    }

    fn disk(&self) -> String {
        fs::read_to_string(self.root.join("Project.md")).unwrap()
    }

    fn split(&mut self) {
        let other = self.root.join("Other.md");
        self.shell.update_in(self.cx, |s, window, cx| {
            assert!(s.add_pane(Side::Right, window, cx));
            s.open_note(&other, cx);
            s.focus_pane(s.active, window, cx);
        });
        settle(self.cx);
    }
}

fn added() -> String {
    BOARD.replace("- [ ] a\n", "- [ ] a\n- [ ] café\n")
}

#[gpui::test]
fn the_text_button_keeps_the_card_being_typed(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-text");
    o.type_card();
    o.click("board-toggle", 1);
    assert!(o.cx.debug_bounds("column-0").is_none(), "the text is shown");
    assert_eq!(o.text(), added());
    o.shell.update_in(o.cx, |s, window, cx| assert!(s.pane().editor.focus_handle(cx).is_focused(window)));
}

#[gpui::test]
fn the_text_button_keeps_the_card_being_rewritten(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-rewrite");
    o.click("card-1-0", 2);
    o.cx.simulate_input("old");
    o.click("board-toggle", 1);
    assert_eq!(o.text(), BOARD.replace("- [ ] b\n", "- [ ] bold\n"));
}

#[gpui::test]
fn the_text_button_of_the_other_pane_keeps_the_card(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-split");
    o.split();
    o.type_card();
    o.shell.update_in(o.cx, |s, window, cx| s.focus_group(1, window, cx));
    settle(o.cx);
    o.click("board-toggle", 1);
    assert!(o.cx.debug_bounds("column-0").is_none(), "the text is shown");
    assert_eq!(o.text(), added());
    let other = o.shell.read_with(o.cx, |s, cx| s.panes[1].editor.read(cx).text().to_string());
    assert_eq!(other, "# Other\n");
}

#[gpui::test]
fn a_tab_closed_keeps_the_card(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-close");
    o.type_card();
    o.shell.update_in(o.cx, |s, window, cx| s.close_tab(0, window, cx));
    settle(o.cx);
    assert_eq!(o.disk(), added());
}

#[gpui::test]
fn another_note_opened_there_keeps_the_card(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-open");
    o.type_card();
    let other = o.root.join("Other.md");
    o.shell.update(o.cx, |s, cx| s.open_note(&other, cx));
    settle(o.cx);
    assert_eq!(o.disk(), added());
    assert_eq!(o.text(), "# Other\n");
}

#[gpui::test]
fn the_window_closed_from_another_tab_keeps_the_card(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-quit");
    o.type_card();
    o.shell.update_in(o.cx, |s, window, cx| s.add_tab(window, cx));
    settle(o.cx);
    assert!(o.shell.update_in(o.cx, |s, window, cx| s.may_close_window(window, cx)));
    assert_eq!(o.disk(), added());
}

#[gpui::test]
fn a_page_over_the_board_keeps_the_card(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-page");
    o.type_card();
    let folder = o.root.to_path_buf();
    o.shell.update_in(o.cx, |s, window, cx| s.open_listing(folder, window, cx));
    settle(o.cx);
    assert_eq!(o.text(), added());
}

#[gpui::test]
fn a_picture_over_the_board_keeps_the_card(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-picture");
    o.type_card();
    let picture = o.root.join("Image.png");
    o.shell.update(o.cx, |s, cx| s.open_note(&picture, cx));
    settle(o.cx);
    assert_eq!(o.text(), added());
}

#[gpui::test]
fn a_board_in_the_trash_has_the_card(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-trash");
    o.type_card();
    let (root, note) = (o.root.to_path_buf(), o.root.join("Project.md"));
    o.shell.update(o.cx, |s, cx| s.trash(&root, &note, cx));
    let trashed = o.shell.read_with(o.cx, |s, _| match &s.toasts.last().unwrap().undo {
        Some(Undo::PutBack(from, _)) => from.clone(),
        other => panic!("{other:?}"),
    });
    assert_eq!(fs::read_to_string(trashed).unwrap(), added());
}

#[gpui::test]
fn undo_keeps_the_card_for_redo(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-undo");
    o.type_card();
    o.cx.simulate_keystrokes("enter escape");
    settle(o.cx);
    assert_eq!(o.text(), added());
    o.click("card-0-1", 2);
    o.cx.simulate_input("s");
    o.cx.simulate_keystrokes("secondary-z");
    settle(o.cx);
    assert_eq!(o.text(), added(), "what was typed is undone first");
    o.cx.simulate_keystrokes("secondary-shift-z");
    settle(o.cx);
    assert_eq!(o.text(), BOARD.replace("- [ ] a\n", "- [ ] a\n- [ ] cafés\n"));
}

#[gpui::test]
fn the_note_previewed_after_a_board_stays_a_preview(cx: &mut TestAppContext) {
    let mut o = board(cx, "field-preview");
    let (note, other) = (o.root.join("Project.md"), o.root.join("Other.md"));
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options().write(true).open(&other).unwrap().set_modified(old).unwrap();
    o.shell.update_in(o.cx, |s, window, cx| {
        s.close_tab(0, window, cx);
        window.focus(s.nav.focus(), cx);
        s.preview_note(&note, window, cx);
    });
    settle(o.cx);
    o.type_card();
    o.shell.update_in(o.cx, |s, window, cx| {
        window.focus(s.nav.focus(), cx);
        s.preview_note(&other, window, cx);
    });
    settle(o.cx);
    let shown =
        o.shell.read_with(o.cx, |s, _| (s.panes.len(), s.pane().path.clone(), s.pane().preview, s.pane().dirty));
    assert_eq!(shown, (1, Some(other.clone()), true, false));
    assert!(o.shell.read_with(o.cx, |s, _| s.pane().peek), "nor is it in the history");
    o.cx.executor().advance_clock(notes::SAVE_DELAY * 2);
    settle(o.cx);
    assert_eq!(fs::metadata(&other).unwrap().modified().unwrap(), old);
    assert_eq!(o.disk(), added());
}

#[gpui::test]
fn a_change_saved_before_it_is_told_of_counts(cx: &mut TestAppContext) {
    let o = board(cx, "field-told");
    let add = |s: &mut Shell, card: &str, cx: &mut Context<Shell>| {
        s.board_edit(|text| crate::views::kanban::add_card(text, 0, card), cx);
    };
    o.shell.update(o.cx, |s, cx| {
        s.pane_mut().preview = true;
        add(s, "café", cx);
        s.flush(cx);
    });
    settle(o.cx);
    assert!(!o.shell.read_with(o.cx, |s, _| s.pane().preview || s.pane().dirty));
    assert_eq!(o.disk(), added());
    let editor = o.shell.read_with(o.cx, |s, _| s.pane().editor.clone());
    o.shell.update(o.cx, |s, cx| {
        add(s, "one", cx);
        s.flush(cx);
        editor.update(cx, |e, cx| e.rewrite(BOARD, cx));
    });
    settle(o.cx);
    o.cx.executor().advance_clock(notes::SAVE_DELAY * 2);
    settle(o.cx);
    assert_eq!(o.disk(), BOARD);
}

#[gpui::test]
fn back_returns_to_a_previewed_board_that_was_written(cx: &mut TestAppContext) {
    let o = board(cx, "field-back");
    let (second, other) = (o.root.join("Second.md"), o.root.join("Other.md"));
    fs::write(&second, BOARD).unwrap();
    o.shell.update(o.cx, |s, cx| s.rescan(cx));
    o.shell.update_in(o.cx, |s, window, cx| {
        window.focus(s.nav.focus(), cx);
        s.preview_note(&second, window, cx);
    });
    settle(o.cx);
    assert!(o.shell.read_with(o.cx, |s, _| s.pane().preview && s.pane().peek));
    o.shell.update(o.cx, |s, cx| {
        s.board_edit(|text| crate::views::kanban::tick(text, (0, 0)), cx);
        s.flush(cx);
    });
    settle(o.cx);
    o.shell.update_in(o.cx, |s, window, cx| window.focus(s.pane().board.focus(), cx));
    settle(o.cx);
    o.shell.update_in(o.cx, |s, window, cx| s.open(&other, window, cx));
    settle(o.cx);
    o.shell.update_in(o.cx, |s, window, cx| s.travel(false, window, cx));
    settle(o.cx);
    assert_eq!(o.shell.read_with(o.cx, |s, _| s.pane().path.clone()), Some(second));
}
