//! Vim mode, worked with the keys as a person does: every key goes in as the window gets it.

use super::properties::{Window, open};
use super::*;

/// The window of `properties::open` with Vim keys on, the cursor at the start of `text`.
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

/// The mode, the line being typed or what was said, and the keys under way.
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
    let mut w = vim(cx, "vim-base", "un deux trois\nquatre\n");
    assert_eq!(mode(&mut w), "Normal");
    assert!(w.cx.debug_bounds("vim-mode").is_some(), "the status line shows the mode");
    w.typed("x");
    assert_eq!(w.text(), "n deux trois\nquatre\n");
    w.typed("w2d");
    assert_eq!(status(&mut w), ("Normal", String::new(), "2d".into()));
    w.typed("w");
    assert_eq!(w.text(), "n \nquatre\n");
    w.typed("u");
    assert_eq!(w.text(), "n deux trois\nquatre\n", "one command, one step");
    // An insertion is one step, whatever the time it takes and the lines it makes.
    w.typed("cw");
    assert_eq!(mode(&mut w), "Insertion");
    w.typed("là ");
    w.cx.executor().advance_clock(Duration::from_secs(5));
    w.typed("bas");
    w.keys("enter");
    w.typed("fin");
    w.keys("escape");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("n là bas\nfin trois\nquatre\n", "Normal"));
    w.typed("u");
    assert_eq!(w.text(), "n deux trois\nquatre\n");
    w.keys("ctrl-r");
    assert_eq!(w.text(), "n là bas\nfin trois\nquatre\n");
    // Capital letters and signs, as the window names them: a letter with Shift, a sign without.
    // The empty line that ends the note is a line, as the page shows it.
    w.keys("g g shift-g k");
    assert_eq!(w.caret(), w.text().find("quatre").unwrap());
    w.typed("Azut");
    w.keys("escape");
    w.typed("0~");
    assert!(w.text().ends_with("Quatrezut\n"), "{:?}", w.text());
    w.typed("$");
    assert_eq!(&w.text()[w.caret()..], "t\n");
}

#[gpui::test]
fn off_nothing_is_caught(cx: &mut TestAppContext) {
    let mut w = open(cx, "vim-off", "un\n");
    place(&mut w, 0);
    assert!(w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).vim_status().is_none()));
    w.typed("dd:w");
    assert_eq!(w.text(), "dd:wun\n");
    assert!(w.cx.debug_bounds("vim-mode").is_none());
    // Turned off while commands are awaited, letters are letters again.
    switch(&mut w);
    w.typed("0x2d");
    assert_eq!(w.text(), "d:wun\n");
    switch(&mut w);
    w.typed("é");
    assert_eq!(w.text(), "éd:wun\n");
    assert_eq!(w.shell.read_with(w.cx, |s, _| s.prefs.vim.clone()), "off");
}

#[gpui::test]
fn the_shortcuts_of_the_app_still_work(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-app", "un deux\n");
    w.keys("secondary-p");
    assert!(w.shell.read_with(w.cx, |s, _| s.palette.is_some()), "the palette opens from normal mode");
    // A field of the window is not in Vim mode.
    w.typed("jj");
    let typed = w.shell.read_with(w.cx, |s, cx| s.palette.as_ref().unwrap().read(cx).typed_text().to_string());
    assert_eq!(typed, "jj");
    w.keys("escape");
    assert_eq!(w.text(), "un deux\n");
    // Everything selected with the app's shortcut is a visual selection for Vim.
    w.keys("secondary-a");
    assert_eq!(mode(&mut w), "Visuel");
    w.typed("d");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("", "Normal"));
    w.typed("u");
    assert_eq!(w.text(), "un deux\n");
    // Alt with a letter is a shortcut, on Linux too where the window tells the letter.
    w.keys("alt-x");
    assert_eq!(w.text(), "un deux\n");
}

#[gpui::test]
fn visual_mode_selects(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-visual", "un deux\ntrois\nquatre\n");
    w.typed("wve");
    assert_eq!((selected(&mut w).as_str(), mode(&mut w)), ("deux", "Visuel"));
    w.keys("left");
    assert_eq!(selected(&mut w), "deu");
    w.typed("oh");
    assert_eq!(selected(&mut w), " deu", "the other end moves");
    w.keys("escape");
    assert_eq!((selected(&mut w).as_str(), w.caret(), mode(&mut w)), ("", 2, "Normal"));
    w.typed("jVk");
    assert_eq!((selected(&mut w).as_str(), mode(&mut w)), ("un deux\ntrois", "Visuel, lignes"));
    w.typed("d");
    assert_eq!(w.text(), "quatre\n");
    // A selection of the pointer, then a command.
    let from = w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).point_of(1)).unwrap();
    let to = w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).point_of(4)).unwrap();
    w.cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::none());
    w.cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    w.cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    w.settle();
    assert_eq!((selected(&mut w).as_str(), mode(&mut w)), ("uat", "Visuel"));
    w.typed("cX");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("qXre\n", "Insertion"));
}

#[gpui::test]
fn search_and_commands_have_a_line(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-search", "un deux\ntrois deux\n");
    w.typed("/deux");
    assert_eq!(status(&mut w), ("Normal", "/deux".into(), String::new()), "the sign is shown once");
    w.keys("enter");
    assert_eq!((w.caret(), status(&mut w).1.as_str()), (3, ""));
    let lit = |w: &mut Window| w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).found_lit());
    assert_eq!(lit(&mut w), [3..7, 14..18]);
    w.typed("n");
    assert_eq!(w.caret(), 14);
    w.typed(":noh");
    w.keys("enter");
    assert!(lit(&mut w).is_empty());
    w.typed("?zut");
    w.keys("enter");
    assert_eq!((w.caret(), status(&mut w).1.as_str()), (14, "Introuvable : zut"));
    w.typed(":foo");
    w.keys("enter");
    assert_eq!(status(&mut w).1, "Commande inconnue : foo");
    w.typed("h");
    assert_eq!(status(&mut w).1, "", "said until the next key");
}

#[gpui::test]
fn w_saves_and_q_closes_the_tab(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-ex", "un\n");
    w.typed("x:w");
    w.keys("enter");
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "n\n", "saved at once, before the delay");
    let other = w.root.join("Autre.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open_aside(&other, window, cx));
    w.settle();
    assert_eq!(mode(&mut w), "Normal");
    w.typed("GAfin");
    w.keys("escape");
    w.typed(":wq");
    w.keys("enter");
    assert!(fs::read_to_string(&other).unwrap().ends_with("# Autre\nfin"), "{:?}", fs::read_to_string(&other));
    assert_eq!(w.shell.read_with(w.cx, |s, _| (s.panes.len(), s.pane().path.clone())), (1, Some(w.note.clone())));
    // The last tab gives way to an empty note.
    w.typed(":q");
    w.keys("enter");
    assert_eq!(w.shell.read_with(w.cx, |s, _| (s.panes.len(), s.pane().path.clone())), (1, None));
}

#[gpui::test]
fn registers_pass_from_a_note_to_the_next(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-notes", "un deux\n");
    w.typed("ywA");
    let other = w.root.join("Andy Clark.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&other, window, cx));
    w.settle();
    assert_eq!(mode(&mut w), "Normal", "another note starts in normal mode");
    w.typed("ggP");
    assert!(w.text().starts_with("un # Andy"), "{:?}", w.text());
}

#[gpui::test]
fn escape_closes_what_is_open_first(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-escape", "un\n");
    w.typed("A [[And");
    let list = |w: &mut Window| w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).completing());
    assert!(list(&mut w), "names are offered while typing");
    w.keys("escape");
    assert_eq!((list(&mut w), mode(&mut w)), (false, "Insertion"));
    w.keys("escape");
    assert_eq!(mode(&mut w), "Normal");
    assert!(!list(&mut w), "and not in normal mode");
    // The search bar, from normal mode.
    w.keys("secondary-f");
    w.typed("un");
    w.keys("escape");
    assert_eq!((mode(&mut w), w.caret()), ("Normal", 0));
    w.typed("x");
    assert_eq!(w.text(), "n [[And\n");
}

#[gpui::test]
fn an_input_method_types_in_insert_mode_only(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let mut w = vim(cx, "vim-ime", "un\n");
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
    // What is composed in normal mode writes nothing; the letters that come of it are commands.
    compose(&mut w, "´", "x");
    assert_eq!(w.text(), "n\n");
    w.typed("a");
    assert!(accepts(&mut w));
    compose(&mut w, "に", "日本");
    assert_eq!(w.text(), "n日本\n");
    // While letters are composed, keys go to the input method.
    w.shell.clone().update_in(w.cx, |s, window, cx| {
        s.pane().editor.clone().update(cx, |e, cx| e.replace_and_mark_text_in_range(None, "´", None, window, cx))
    });
    w.keys("escape");
    assert_eq!(mode(&mut w), "Insertion");
    w.typed("é");
    w.keys("escape");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("n日本é\n", "Normal"));
    w.typed(".");
    w.typed("/日");
    assert!(accepts(&mut w), "the line after / takes any letter");
}
