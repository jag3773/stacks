//! The library's list: made beside an existing one, each of its views computed, renamed, and its rows edited many at
//! a time; so are those of a batch view of the plugin.

use super::super::library::{Cx, click, command, message, set, settings, until};
use super::*;
use crate::views::library::batch::Batch;

const NOTES: [(&str, &str); 5] = [
    ("dijkstra1968", "status: queued\ncollections: []\nattachments: \"\""),
    ("hooker1989", "status: queued"),
    ("porter2011", "status: reading\ncollections: [\"[[Plan]]\"]\nattachments: [\"[[porter2011.pdf]]\"]"),
    ("knuth1968", "status: shelved\ncollections: [\"[[Plan]]\"]\nattachments: [\"[[knuth1968.EPUB]]\"]"),
    ("hopper1952", "status: shelved\ncollections: [\"[[Plan]]\"]\npdf: \"[[hopper-scan.pdf]]\""),
];
const VIEWS: [(&str, &[&str]); 7] = [
    ("Library", &["dijkstra1968", "hooker1989", "hopper1952", "knuth1968", "porter2011"]),
    ("Queued", &["dijkstra1968", "hooker1989"]),
    ("Reading", &["porter2011"]),
    ("Reviewing", &[]),
    ("Processed", &[]),
    ("Shelved", &["hopper1952", "knuth1968"]),
    ("Unfiled", &["dijkstra1968", "hooker1989"]),
];
const BATCH_VIEW: &str = "filters:\n  and:\n    - file.inFolder(\"References\")\n    - file.hasProperty(\"citekey\")\nviews:\n  - type: stacks-batch\n    name: Queued\n    filters: note[\"status\"] == \"queued\"\n";

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    settings(root, "{}", cx);
    fs::create_dir_all(root.join("References/attachments")).unwrap();
    for (name, more) in NOTES {
        let text = format!("---\ncitekey: {name}\ntitle: {name}\n{more}\n---\n");
        fs::write(root.join(format!("References/{name}.md")), text).unwrap();
    }
    for file in ["porter2011.pdf", "knuth1968.EPUB", "hopper-scan.pdf"] {
        fs::write(root.join("References/attachments").join(file), "%PDF").unwrap();
    }
    fs::write(root.join("References/Lecture.md"), "---\ntitle: Pas une référence\n---\n").unwrap();
    fs::write(root.join("Liste.base"), BATCH_VIEW).unwrap();
    j.settle(cx);

    command("créer la liste de la bibliothèque", cx);
    until("the list", cx, |cx| shell.read_with(cx, |s, _| s.library_in_sight()));
    assert_eq!(set(shell, cx).library_base, "Stacks.base");
    assert_eq!(fs::read_to_string(root.join("Liste.base")).unwrap(), BATCH_VIEW);
    let list = |cx: &mut Cx| shell.read_with(cx, |s, _| s.pane().list_view().cloned()).expect("a list");
    let rows = |cx: &mut Cx| {
        let list = list(cx);
        // The groups have lines too.
        let row = |line: &String| Some(line.split('|').next()?.to_string()).filter(|name| !name.ends_with(')'));
        let mut names: Vec<String> = list.read_with(cx, |v, _| v.drawn().iter().filter_map(row).collect());
        names.sort();
        names
    };
    for (at, (name, expected)) in VIEWS.iter().enumerate() {
        list(cx).update(cx, |v, cx| v.show_view(at, cx));
        settle(cx);
        assert_eq!(rows(cx), *expected, "{name}: {:?}", list(cx).read_with(cx, |v, _| v.drawn()));
    }
    // The filter of « Missing file » is one the lists do not know: all the rows, and the page says so.
    list(cx).update(cx, |v, cx| v.show_view(VIEWS.len(), cx));
    settle(cx);
    assert!(cx.debug_bounds("base-notice").is_some() && rows(cx) == VIEWS[0].1);

    // Renamed here, the settings follow.
    fs::create_dir(root.join("Listes")).unwrap();
    let (from, to) = (root.join("Stacks.base"), root.join("Listes/Sources.base"));
    fs::rename(&from, &to).unwrap();
    shell.update(cx, |s, cx| s.relocate(&from, &to, false, cx));
    until("the settings", cx, |cx| set(shell, cx).library_base == "Listes/Sources.base");

    // The rows of a batch view, all selected, then edited.
    j.settle(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Liste.base"), window, cx));
    until("the batch view", cx, |cx| rows(cx).len() == 2);
    assert!(cx.debug_bounds("base-notice").is_none(), "a batch view of the plugin is a table like any other here");
    click("base-check-all", cx);
    click("base-act-library-batch", cx);
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Batch>()).expect("the dialog");
    until("the preview", cx, |cx| view.read_with(cx, |v, _| v.shown().is_some()));
    assert_eq!(view.read_with(cx, |v, _| v.labels()[0].clone()), "Sélectionnées");
    click("batch-status-1", cx);
    until("the preview", cx, |cx| view.read_with(cx, |v, _| v.shown().is_some_and(|plan| plan.todo().count() == 2)));
    cx.simulate_keystrokes("enter");
    message(shell, Tone::Done, "2 modifié(s)", cx);
    j.settle(cx);
    until("the rows left", cx, |cx| rows(cx).is_empty());

    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    settle(cx);
    for folder in ["References", "Listes"] {
        fs::remove_dir_all(root.join(folder)).unwrap();
    }
    for file in ["Liste.base", ::library::settings::SETTINGS_PATH] {
        fs::remove_file(root.join(file)).unwrap();
    }
    j.settle(cx);
}
