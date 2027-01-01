use super::properties::{Window, open};
use super::*;

pub(super) fn vim<'a>(cx: &'a mut TestAppContext, name: &str, text: &str) -> Window<'a> {
    let mut w = open(cx, name, text);
    switch(&mut w);
    place(&mut w, 0);
    w
}

pub(super) fn switch(w: &mut Window) {
    w.shell.update_in(w.cx, |s, window, cx| s.toggle_vim(window, cx));
    w.settle();
}

pub(super) fn place(w: &mut Window, at: usize) {
    w.shell.update(w.cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.place_cursor(at, cx)));
    w.settle();
}

pub(super) fn status(w: &mut Window) -> (&'static str, String, String) {
    w.shell.read_with(w.cx, |s, cx| {
        let vim = s.pane().editor.read(cx).vim_status().expect("Vim mode is on");
        (vim.mode, vim.prompt.or(vim.said).unwrap_or_default(), vim.keys)
    })
}

pub(super) fn mode(w: &mut Window) -> &'static str {
    status(w).0
}

pub(super) fn selected(w: &mut Window) -> String {
    w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).selected_text())
}

#[gpui::test]
fn commands_typing_and_undo(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-base", "to four seven\nsquare\n");
    assert_eq!(mode(&mut w), "Normal");
    assert!(w.cx.debug_bounds("vim-mode").is_some(), "the status line shows the mode");
    w.typed("x");
    assert_eq!(w.text(), "o four seven\nsquare\n");
    w.typed("w2d");
    assert_eq!(status(&mut w), ("Normal", String::new(), "2d".into()));
    w.typed("w");
    assert_eq!(w.text(), "o \nsquare\n");
    w.typed("u");
    assert_eq!(w.text(), "o four seven\nsquare\n", "one command, one step");
    w.typed("cw");
    assert_eq!(mode(&mut w), "Insert");
    w.typed("café ");
    w.cx.executor().advance_clock(Duration::from_secs(5));
    w.typed("bar");
    w.keys("enter");
    w.typed("end");
    w.keys("escape");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("o café bar\nend seven\nsquare\n", "Normal"));
    w.typed("u");
    assert_eq!(w.text(), "o four seven\nsquare\n");
    w.keys("ctrl-r");
    assert_eq!(w.text(), "o café bar\nend seven\nsquare\n");
    w.keys("g g shift-g k");
    assert_eq!(w.caret(), w.text().find("square").unwrap());
    w.typed("As");
    w.keys("escape");
    w.typed("0~");
    assert!(w.text().ends_with("Squares\n"), "{:?}", w.text());
    w.typed("$");
    assert_eq!(&w.text()[w.caret()..], "s\n");
}

#[gpui::test]
fn off_nothing_is_caught(cx: &mut TestAppContext) {
    let mut w = open(cx, "vim-off", "on\n");
    place(&mut w, 0);
    assert!(w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).vim_status().is_none()));
    w.typed("dd:w");
    assert_eq!(w.text(), "dd:won\n");
    assert!(w.cx.debug_bounds("vim-mode").is_none());
    switch(&mut w);
    w.typed("0x2d");
    assert_eq!(w.text(), "d:won\n");
    switch(&mut w);
    w.typed("é");
    assert_eq!(w.text(), "éd:won\n");
    assert_eq!(w.shell.read_with(w.cx, |s, _| s.prefs.vim.clone()), "off");
}

#[gpui::test]
fn the_shortcuts_of_the_app_still_work(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-app", "to four\n");
    w.keys("secondary-p");
    assert!(w.shell.read_with(w.cx, |s, _| s.palette.is_some()), "the palette opens from normal mode");
    w.typed("jj");
    let typed = w.shell.read_with(w.cx, |s, cx| s.palette.as_ref().unwrap().read(cx).typed_text().to_string());
    assert_eq!(typed, "jj");
    w.keys("escape");
    assert_eq!(w.text(), "to four\n");
    w.keys("secondary-a");
    assert_eq!(mode(&mut w), "Visual");
    w.typed("d");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("", "Normal"));
    w.typed("u");
    assert_eq!(w.text(), "to four\n");
    w.keys("alt-x");
    assert_eq!(w.text(), "to four\n");
}

#[gpui::test]
fn visual_mode_selects(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-visual", "to four\nseven\nsquare\n");
    w.typed("wve");
    assert_eq!((selected(&mut w).as_str(), mode(&mut w)), ("four", "Visual"));
    w.keys("left");
    assert_eq!(selected(&mut w), "fou");
    w.typed("oh");
    assert_eq!(selected(&mut w), " fou", "the other end moves");
    w.keys("escape");
    assert_eq!((selected(&mut w).as_str(), w.caret(), mode(&mut w)), ("", 2, "Normal"));
    w.typed("jVk");
    assert_eq!((selected(&mut w).as_str(), mode(&mut w)), ("to four\nseven", "Visual line"));
    w.typed("d");
    assert_eq!(w.text(), "square\n");
    let from = w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).point_of(1)).unwrap();
    let to = w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).point_of(4)).unwrap();
    w.cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::none());
    w.cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    w.cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    w.settle();
    assert_eq!((selected(&mut w).as_str(), mode(&mut w)), ("qua", "Visual"));
    w.typed("cX");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("sXre\n", "Insert"));
}

#[gpui::test]
fn search_and_commands_have_a_line(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-search", "to four\nseven four\n");
    w.typed("/four");
    assert_eq!(status(&mut w), ("Normal", "/four".into(), String::new()), "the sign is shown once");
    w.keys("enter");
    assert_eq!((w.caret(), status(&mut w).1.as_str()), (3, ""));
    let lit = |w: &mut Window| w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).found_lit());
    assert_eq!(lit(&mut w), [3..7, 14..18]);
    w.typed("n");
    assert_eq!(w.caret(), 14);
    w.typed(":noh");
    w.keys("enter");
    assert!(lit(&mut w).is_empty());
    w.typed("?zip");
    w.keys("enter");
    assert_eq!((w.caret(), status(&mut w).1.as_str()), (14, "Not found: zip"));
    w.typed(":foo");
    w.keys("enter");
    assert_eq!(status(&mut w).1, "Unknown command: foo");
    w.typed("h");
    assert_eq!(status(&mut w).1, "", "said until the next key");
}

#[gpui::test]
fn w_saves_and_q_closes_the_tab(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-ex", "on\n");
    w.typed("x:w");
    w.keys("enter");
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "n\n", "saved at once, before the delay");
    let other = w.root.join("Annex.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open_aside(&other, window, cx));
    w.settle();
    assert_eq!(mode(&mut w), "Normal");
    w.typed("GAend");
    w.keys("escape");
    w.typed(":wq");
    w.keys("enter");
    assert!(fs::read_to_string(&other).unwrap().ends_with("# Annex\nend"), "{:?}", fs::read_to_string(&other));
    assert_eq!(w.shell.read_with(w.cx, |s, _| (s.panes.len(), s.pane().path.clone())), (1, Some(w.note.clone())));
    w.typed(":q");
    w.keys("enter");
    assert_eq!(w.shell.read_with(w.cx, |s, _| (s.panes.len(), s.pane().path.clone())), (1, None));
}

#[gpui::test]
fn registers_pass_from_a_note_to_the_next(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-notes", "to four\n");
    w.typed("ywA");
    let other = w.root.join("Andy Clark.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&other, window, cx));
    w.settle();
    assert_eq!(mode(&mut w), "Normal", "another note starts in normal mode");
    w.typed("ggP");
    assert!(w.text().starts_with("to # Andy"), "{:?}", w.text());
}

#[gpui::test]
fn escape_closes_what_is_open_first(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-escape", "on\n");
    w.typed("A [[And");
    let list = |w: &mut Window| w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).completing());
    assert!(list(&mut w), "names are offered while typing");
    w.keys("escape");
    assert_eq!((list(&mut w), mode(&mut w)), (false, "Insert"));
    w.keys("escape");
    assert_eq!(mode(&mut w), "Normal");
    assert!(!list(&mut w), "and not in normal mode");
    w.keys("secondary-f");
    w.typed("on");
    w.keys("escape");
    assert_eq!((mode(&mut w), w.caret()), ("Normal", 0));
    w.typed("x");
    assert_eq!(w.text(), "n [[And\n");
}

#[gpui::test]
fn an_input_method_types_in_insert_mode_only(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let mut w = vim(cx, "vim-ime", "on\n");
    let compose = |w: &mut Window, marked: &str, done: &str| {
        w.shell.clone().update_in(w.cx, |s, window, cx| {
            s.pane().editor.clone().update(cx, |e, cx| {
                e.replace_and_mark_text_in_range(None, marked, None, window, cx);
                e.replace_text_in_range(None, done, window, cx);
            })
        });
        w.settle();
    };
    let accepts = |w: &mut Window| {
        w.shell.clone().update_in(w.cx, |s, window, cx| {
            s.pane().editor.clone().update(cx, |e, cx| e.accepts_text_input(window, cx))
        })
    };
    assert!(!accepts(&mut w));
    compose(&mut w, "´", "x");
    assert_eq!(w.text(), "n\n");
    w.typed("a");
    assert!(accepts(&mut w));
    compose(&mut w, "に", "日本");
    assert_eq!(w.text(), "n日本\n");
    w.shell.clone().update_in(w.cx, |s, window, cx| {
        s.pane().editor.clone().update(cx, |e, cx| e.replace_and_mark_text_in_range(None, "´", None, window, cx))
    });
    w.keys("escape");
    assert_eq!(mode(&mut w), "Insert");
    w.typed("é");
    w.keys("escape");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("n日本é\n", "Normal"));
    w.typed(".");
    w.typed("/日");
    assert!(accepts(&mut w), "the line after / takes any letter");
}
