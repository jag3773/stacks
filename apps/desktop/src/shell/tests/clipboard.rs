//! What goes to the clipboard and comes from it, in a note: files, several cursors, and the menu that says so.

use super::properties::open;
use super::*;
use gpui::{ClipboardEntry, ClipboardItem, ExternalPaths};

/// What the system gives for files copied in its file manager: their paths, and their names as a text.
fn copied(paths: &[PathBuf]) -> ClipboardItem {
    let names = paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
    let mut item = ClipboardItem::new_string(names);
    item.entries.insert(0, ClipboardEntry::ExternalPaths(ExternalPaths(paths.iter().cloned().collect())));
    item
}

#[gpui::test]
fn copied_files_are_pasted_as_dropped_ones_are(cx: &mut TestAppContext) {
    let away = TempDir::new("paste-files-away");
    let (photo, report) = (away.join("photo.png"), away.join("rapport.pdf"));
    fs::write(&photo, "png").unwrap();
    fs::write(&report, "%PDF").unwrap();
    let mut w = open(cx, "paste-files", "un\ndeux");
    w.cx.write_to_clipboard(copied(&[photo.clone(), report]));
    w.keys("secondary-home secondary-v");
    assert_eq!(w.text(), "un\n![[photo.png]]\n[[rapport.pdf]]\ndeux", "under the line of the cursor");
    assert!(w.root.join("photo.png").is_file() && w.root.join("rapport.pdf").is_file() && photo.is_file());
    w.keys("secondary-z");
    assert_eq!(w.text(), "un\ndeux", "one step to undo");
    // On an empty line, there; in a table, under it.
    for (text, picked, with) in [
        ("un\n\ndeux", "\n\n", "un\n![[photo 2.png]]\n\ndeux"),
        ("| a |\n| - |\n| b |\n\nfin", "b", "| a |\n| - |\n| b |\n![[photo 3.png]]\n\nfin"),
    ] {
        w.pick(text, picked);
        w.keys("left");
        if picked == "\n\n" {
            w.keys("right");
        }
        w.cx.write_to_clipboard(copied(std::slice::from_ref(&photo)));
        w.keys("secondary-v");
        assert_eq!(w.text(), with);
    }
}

#[gpui::test]
fn several_selections_are_cut_and_copied_together(cx: &mut TestAppContext) {
    let mut w = open(cx, "cut-many", "un chat\nun chien\nun rat");
    let held = |w: &mut super::properties::Window| w.cx.read_from_clipboard().and_then(|c| c.text());
    w.keys("secondary-home secondary-d secondary-d secondary-d secondary-c");
    assert_eq!(held(&mut w).as_deref(), Some("un\nun\nun"));
    w.keys("shift-right secondary-x");
    assert_eq!(held(&mut w).as_deref(), Some("un \nun \nun "));
    assert_eq!(w.text(), "chat\nchien\nrat");
    w.keys("secondary-z");
    assert_eq!(w.text(), "un chat\nun chien\nun rat", "one step to undo");
}

#[gpui::test]
fn the_menu_offers_what_it_can_do(cx: &mut TestAppContext) {
    let mut w = open(cx, "menu-honest", "un mot [[Autre]]");
    let entries = |w: &mut super::properties::Window| {
        w.keys("shift-f10");
        let found = w.shell.read_with(w.cx, |s, cx| s.menu_groups(cx).concat().iter().map(|e| e.0).collect::<Vec<_>>());
        w.keys("escape");
        found
    };
    w.keys("secondary-home");
    let bare = entries(&mut w);
    assert!(!bare.contains(&"Couper") && !bare.contains(&"Copier") && bare.contains(&"Coller"), "{bare:?}");
    assert!(bare.contains(&"Faire un lien"));
    w.keys("shift-right shift-right");
    let picked = entries(&mut w);
    assert!(picked.contains(&"Couper") && picked.contains(&"Copier"), "{picked:?}");
    w.keys("end left left left");
    let link = entries(&mut w);
    assert!(link.contains(&"Modifier le lien") && !link.contains(&"Faire un lien"), "{link:?}");
}
