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
