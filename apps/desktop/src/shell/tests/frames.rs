//! What a page made from every note is made from once: a frame shows it again as it was, until something it says
//! changes.

use super::*;
use std::rc::Rc;

#[gpui::test]
fn the_notes_to_read_again_are_drawn_once(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "frames-recall");
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(90 * 86_400);
    let write = |name: &str| {
        fs::write(root.join(name), "texte\n").unwrap();
        fs::File::options().write(true).open(root.join(name)).unwrap().set_modified(long_ago).unwrap();
    };
    let look = |cx: &mut gpui::VisualTestContext| {
        shell.update(cx, |s, cx| s.rescan(cx));
        settle(cx);
        shell.read_with(cx, |s, _| s.recalled())
    };
    let names = |of: &[logic::recall::Recalled]| of.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    write("Ancienne.md");
    let first = look(cx);
    assert_eq!(names(&first), ["Ancienne"]);
    settle(cx);
    assert!(shell.read_with(cx, |s, _| Rc::ptr_eq(&s.recalled(), &first)), "drawn again for a frame");
    // Another note, and the first one gone.
    write("Vieille.md");
    fs::remove_file(root.join("Ancienne.md")).unwrap();
    assert_eq!(names(&look(cx)), ["Vieille"]);
    // The settings of the vault now leave it out.
    let habits = logic::obsidian::Habits::read(r#"{"userIgnoreFilters": ["Vieille.md"]}"#, "", "");
    shell.update(cx, |s, _| s.habits = Rc::new(habits));
    assert!(shell.read_with(cx, |s, _| s.recalled().is_empty()));
}

#[gpui::test]
fn the_rows_of_a_list_page_are_made_once(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "frames-list");
    let dir = root.join("Livres");
    fs::create_dir(&dir).unwrap();
    for (name, rating) in [("Dune", 9), ("Emma", 10)] {
        fs::write(dir.join(format!("{name}.md")), format!("---\nnote: {rating}\n---\n")).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.open_listing(dir.clone(), window, cx));
    settle(cx);
    let rows = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.listed(cx).unwrap());
    let cells = |of: &crate::views::nav::Listed| of.1.iter().map(|(_, cells)| cells.join(" ")).collect::<Vec<_>>();
    let first = rows(cx);
    assert_eq!(cells(&first), ["Dune 9", "Emma 10"]);
    settle(cx);
    assert!(Rc::ptr_eq(&rows(cx), &first), "made again for a frame");
    // Sorted, filtered, then a property alone written by another program: no name, tag or link moves.
    shell.update(cx, |s, cx| s.sort_listing(0, cx));
    shell.update(cx, |s, cx| s.sort_listing(0, cx));
    assert_eq!(cells(&rows(cx)), ["Dune 9", "Emma 10"]);
    shell.update(cx, |s, cx| s.sort_listing(0, cx));
    assert_eq!(cells(&rows(cx)), ["Emma 10", "Dune 9"]);
    cx.simulate_input("dune");
    assert_eq!(cells(&rows(cx)), ["Dune 9"]);
    fs::write(dir.join("Dune.md"), "---\nnote: 7.5\n---\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    assert_eq!(cells(&rows(cx)), ["Dune 7.5"]);
}
