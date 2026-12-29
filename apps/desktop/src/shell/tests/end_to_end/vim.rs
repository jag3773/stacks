//! Vim keys: turned on from the palette, a note written with them, saved with `:w`, closed with `:q`.

use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let note = root.join("Vim.md");
    // A front matter in its own order, Windows line ends: what is not edited is written back as it was.
    fs::write(&note, "---\r\nzeta: 1\r\nalpha:   2\r\n---\r\n# Vim\r\n\r\nun deux trois\r\nquatre  \r\n").unwrap();
    let rc = "nmap j gj\nimap jk <Esc>\n";
    fs::write(root.join(".obsidian.vimrc"), rc).unwrap();
    j.settle(cx);
    shell.update(cx, |s, cx| s.load_vimrc(root, cx));
    shell.update_in(cx, |s, window, cx| s.open(&note, window, cx));
    cx.run_until_parked();
    let mode = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).vim_status().map(|vim| vim.mode))
    };
    assert_eq!(mode(cx), None, "off until asked for");
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input("touches vim");
    cx.simulate_keystrokes("enter");
    assert_eq!(mode(cx), Some("Normal"));
    // Down two lines with the mapped `j`, the second word changed, left with the mapped `jk`; the last line doubled.
    cx.simulate_input("ggjjwcwdouze");
    assert_eq!(mode(cx), Some("Insertion"));
    cx.simulate_input("jkjyyp");
    assert_eq!(mode(cx), Some("Normal"));
    cx.simulate_input(":w");
    cx.simulate_keystrokes("enter");
    let saved = "---\r\nzeta: 1\r\nalpha:   2\r\n---\r\n# Vim\r\n\r\nun douze trois\r\nquatre  \r\nquatre  \r\n";
    assert_eq!(fs::read_to_string(&note).unwrap(), saved);
    // Undone one command at a time, then the tab closed.
    cx.simulate_input("uu:wq");
    cx.simulate_keystrokes("enter");
    assert_eq!(fs::read_to_string(&note).unwrap(), saved.replace("douze", "deux").replacen("quatre  \r\n", "", 1));
    assert!(shell.read_with(cx, |s, _| s.panes.iter().all(|p| p.path.as_ref() != Some(&note))));
    assert_eq!(fs::read_to_string(root.join(".obsidian.vimrc")).unwrap(), rc);
    // Off again: letters are letters.
    shell.update_in(cx, |s, window, cx| s.toggle_vim(window, cx));
    assert_eq!(mode(cx), None);
}
