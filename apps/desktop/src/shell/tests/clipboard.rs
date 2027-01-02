use super::properties::open;
use super::*;
use gpui::{ClipboardEntry, ClipboardItem, ExternalPaths};

fn copied(paths: &[PathBuf]) -> ClipboardItem {
    let names = paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
    let mut item = ClipboardItem::new_string(names);
    item.entries.insert(0, ClipboardEntry::ExternalPaths(ExternalPaths(paths.iter().cloned().collect())));
    item
}

#[gpui::test]
fn copied_files_are_pasted_as_dropped_ones_are(cx: &mut TestAppContext) {
    let away = TempDir::new("paste-files-away");
    let (photo, report) = (away.join("photo.png"), away.join("report.pdf"));
    fs::write(&photo, "png").unwrap();
    fs::write(&report, "%PDF").unwrap();
    let mut w = open(cx, "paste-files", "one\ntwo");
    w.cx.write_to_clipboard(copied(&[photo.clone(), report]));
    w.keys("secondary-home secondary-v");
    assert_eq!(w.text(), "one\n![[photo.png]]\n[[report.pdf]]\ntwo", "under the line of the cursor");
    assert!(w.root.join("photo.png").is_file() && w.root.join("report.pdf").is_file() && photo.is_file());
    w.keys("secondary-z");
    assert_eq!(w.text(), "one\ntwo", "one step to undo");
    for (text, picked, with) in [
        ("one\n\ntwo", "\n\n", "one\n![[photo 2.png]]\n\ntwo"),
        ("| a |\n| - |\n| b |\n\nend", "b", "| a |\n| - |\n| b |\n![[photo 3.png]]\n\nend"),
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
    let mut w = open(cx, "cut-many", "my cat\nmy dog\nmy rat");
    let held = |w: &mut super::properties::Window| w.cx.read_from_clipboard().and_then(|c| c.text());
    w.keys("secondary-home secondary-d secondary-d secondary-d secondary-c");
    assert_eq!(held(&mut w).as_deref(), Some("my\nmy\nmy"));
    w.keys("shift-right secondary-x");
    assert_eq!(held(&mut w).as_deref(), Some("my \nmy \nmy "));
    assert_eq!(w.text(), "cat\ndog\nrat");
    w.keys("secondary-z");
    assert_eq!(w.text(), "my cat\nmy dog\nmy rat", "one step to undo");
}

#[gpui::test]
fn the_menu_offers_what_it_can_do(cx: &mut TestAppContext) {
    let mut w = open(cx, "menu-honest", "my word [[Andy Clark]]");
    let entries = |w: &mut super::properties::Window| {
        w.keys("shift-f10");
        let found = w.shell.read_with(w.cx, |s, cx| s.menu_groups(cx).concat().iter().map(|e| e.0).collect::<Vec<_>>());
        w.keys("escape");
        found
    };
    w.keys("secondary-home");
    let bare = entries(&mut w);
    assert!(!bare.contains(&"Cut") && !bare.contains(&"Copy") && bare.contains(&"Paste"), "{bare:?}");
    assert!(bare.contains(&"Make a link"));
    w.keys("shift-right shift-right");
    let picked = entries(&mut w);
    assert!(picked.contains(&"Cut") && picked.contains(&"Copy"), "{picked:?}");
    w.keys("end left left left");
    let link = entries(&mut w);
    assert!(link.contains(&"Edit the link") && !link.contains(&"Make a link"), "{link:?}");
}
