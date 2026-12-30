//! Pictures and drawings: another program rewrites one, one is shared from where it is enlarged, a diagram of a note goes
//! beside the note, and what a diagram that is not saved says stays said.

use super::enlarge::png;
use super::*;
use crate::views::viewer::{Source, Viewer};
use gpui::{ImgResourceLoader, Resource};

type Cx = gpui::VisualTestContext;

fn wide(path: &Path, cx: &mut Cx) -> Option<i32> {
    let source = Resource::Path(path.to_path_buf().into());
    let read = cx.update(|_, cx| cx.fetch_asset::<ImgResourceLoader>(&source));
    read.and_then(Result::ok).map(|image| image.size(0).width.0)
}

/// The system says that a file changed when it wants to: this waits for it.
fn until(what: &str, cx: &mut Cx, mut done: impl FnMut(&mut Cx) -> bool) {
    let start = std::time::Instant::now();
    loop {
        watch(cx);
        settle(cx);
        if done(cx) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui::test]
fn a_picture_rewritten_elsewhere_is_shown_as_it_is_now(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "picture-outside");
    fs::write(root.join("Vue.png"), png(300, 200)).unwrap();
    fs::write(root.join("Note.md"), "![](Vue.png)\n\nfin").unwrap();
    watch(cx);
    let shown = |wide: f32, cx: &mut Cx| {
        let drawn = |s: &Shell, cx: &App| s.pane().editor.read(cx).enlargeable().first().map(|it| it.1.size.width);
        shell.read_with(cx, drawn) == Some(px(wide))
    };
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Note.md"), window, cx));
    until("the picture in the note", cx, |cx| shown(300., cx));
    fs::write(root.join("Vue.png"), png(120, 80)).unwrap();
    until("the new picture in the note", cx, |cx| shown(120., cx));
    // A drawing too.
    let svg = |wide: u32| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="50"/>"#);
    fs::write(root.join("Plan.svg"), svg(200)).unwrap();
    fs::write(root.join("Autre.md"), "![](Plan.svg)\n\nfin").unwrap();
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Autre.md"), window, cx));
    until("the drawing in the note", cx, |cx| shown(200., cx));
    fs::write(root.join("Plan.svg"), svg(100)).unwrap();
    until("the new drawing in the note", cx, |cx| shown(100., cx));
    // Alone in its tab, and unreadable for a while.
    let picture = root.join("Vue.png");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&picture, window, cx));
    settle(cx);
    assert_eq!(wide(&picture, cx), Some(120));
    fs::write(&picture, b"moitie").unwrap();
    until("the picture cut short", cx, |cx| wide(&picture, cx).is_none());
    fs::write(&picture, png(90, 60)).unwrap();
    until("the new picture in its tab", cx, |cx| wide(&picture, cx) == Some(90));
}

/// The looks at the files are aside, one at a time, and those of a vault that was left are forgotten.
#[gpui::test]
fn pictures_are_looked_at_aside_and_forgotten_with_their_vault(cx: &mut TestAppContext) {
    use crate::ui::pictures::{changes, follow, followed, seen};
    let (root, shell, cx, _config) = start(cx, "picture-aside");
    let picture = root.join("Vue.png");
    fs::write(&picture, png(30, 20)).unwrap();
    cx.update(|_, cx| seen(&picture, cx));
    fs::write(&picture, png(120, 80)).unwrap();
    let before = cx.update(|_, cx| {
        let before = changes(cx);
        (0..3).for_each(|_| follow(cx));
        assert_eq!(changes(cx), before, "the interface waits for no disk");
        before
    });
    settle(cx);
    assert_eq!(cx.update(|_, cx| changes(cx)), before + 1);
    // The next change starts a look again.
    fs::write(&picture, png(200, 80)).unwrap();
    cx.update(|_, cx| follow(cx));
    settle(cx);
    assert_eq!(cx.update(|_, cx| changes(cx)), before + 2);
    // Another vault, then this one again: the picture is read as it is by now.
    assert_eq!(wide(&picture, cx), None);
    settle(cx);
    assert_eq!(wide(&picture, cx), Some(200));
    let other = root.join("Autre coffre");
    fs::create_dir(&other).unwrap();
    shell.update_in(cx, |s, window, cx| s.switch_to(other, window, cx));
    assert_eq!(cx.update(|_, cx| followed(cx)), 0);
    fs::write(&picture, png(90, 60)).unwrap();
    wide(&picture, cx);
    settle(cx);
    assert_eq!(wide(&picture, cx), Some(90));
}

/// The list has an end, and what leaves it leaves the memory of gpui too: however many were shown, a picture is never
/// one that its file no longer holds.
#[gpui::test]
fn past_the_most_pictures_followed_the_oldest_are_let_go(cx: &mut TestAppContext) {
    use crate::ui::pictures::{MOST, changes, follow, followed, seen};
    let (root, _shell, cx, _config) = start(cx, "picture-most");
    let many = |from: usize, count: usize, cx: &mut Cx| {
        cx.update(|_, cx| (from..from + count).for_each(|i| seen(&root.join(format!("{i}.png")), cx)));
        settle(cx);
    };
    let show = |path: &Path, cx: &mut Cx| {
        cx.update(|_, cx| seen(path, cx));
        wide(path, cx);
        settle(cx);
        wide(path, cx)
    };
    let (old, new) = (root.join("Vieille.png"), root.join("Vue.png"));
    for path in [&old, &new] {
        fs::write(path, png(30, 20)).unwrap();
    }
    assert_eq!(show(&old, cx), Some(30));
    many(0, MOST, cx);
    assert_eq!(cx.update(|_, cx| followed(cx)), MOST);
    // Past the most, a picture is followed like any other.
    assert_eq!(show(&new, cx), Some(30));
    assert_eq!(cx.update(|_, cx| followed(cx)), MOST);
    fs::write(&new, png(120, 80)).unwrap();
    let before = cx.update(|_, cx| changes(cx));
    cx.update(|_, cx| follow(cx));
    settle(cx);
    assert_eq!(cx.update(|_, cx| changes(cx)), before + 1);
    assert_eq!(show(&new, cx), Some(120));
    // The one that left the list is read again when it is shown again.
    fs::write(&old, png(200, 80)).unwrap();
    assert_eq!(show(&old, cx), Some(200));
    // One still shown is not the one that goes.
    many(MOST, MOST - 1, cx);
    cx.update(|_, cx| seen(&old, cx));
    many(2 * MOST, 10, cx);
    fs::write(&old, png(90, 60)).unwrap();
    cx.update(|_, cx| follow(cx));
    settle(cx);
    assert_eq!(cx.update(|_, cx| changes(cx)), before + 2);
    // A page that shows more than the most by itself keeps them all: they would push each other out without end.
    many(4 * MOST, MOST + 10, cx);
    assert_eq!(cx.update(|_, cx| followed(cx)), MOST + 10);
    many(0, 1, cx);
    assert_eq!(cx.update(|_, cx| followed(cx)), MOST);
}

/// A picture alone in its tab is asked for once, however long it is looked at: it is not one of those that go.
#[gpui::test]
fn a_picture_alone_in_its_tab_stays_followed(cx: &mut TestAppContext) {
    use crate::ui::pictures::{MOST, followed, seen};
    let (root, shell, cx, _config) = start(cx, "picture-alone");
    let picture = root.join("Vue.png");
    fs::write(&picture, png(300, 200)).unwrap();
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&picture, window, cx));
    until("the picture in its tab", cx, |cx| wide(&picture, cx) == Some(300));
    for others in [0..MOST, MOST..MOST + 10] {
        cx.update(|_, cx| others.for_each(|i| seen(&root.join(format!("{i}.png")), cx)));
        settle(cx);
    }
    assert_eq!(cx.update(|_, cx| followed(cx)), MOST);
    fs::write(&picture, png(120, 80)).unwrap();
    until("the new picture in its tab", cx, |cx| wide(&picture, cx) == Some(120));
}

/// Renamed while it is open, it is read under its new name: it is followed there.
#[gpui::test]
fn a_picture_renamed_in_its_tab_stays_followed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "picture-renamed");
    let (was, now) = (root.join("Vue.png"), root.join("Port.png"));
    fs::write(&was, png(300, 200)).unwrap();
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&was, window, cx));
    until("the picture in its tab", cx, |cx| wide(&was, cx) == Some(300));
    fs::rename(&was, &now).unwrap();
    shell.update(cx, |s, cx| s.relocate(&was, &now, false, cx));
    until("the picture under its new name", cx, |cx| wide(&now, cx) == Some(300));
    fs::write(&now, png(120, 80)).unwrap();
    until("the new picture in its tab", cx, |cx| wide(&now, cx) == Some(120));
}

/// Enlarged from a note, a picture is a picture, not a drawing.
#[gpui::test]
fn an_enlarged_picture_is_not_called_a_drawing(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "picture-said");
    fs::write(root.join("Vue.png"), b"pas une image").unwrap();
    let show = |source: Source, cx: &mut Cx| -> Entity<Viewer> {
        shell.update_in(cx, |s, window, cx| s.show_figure(source, window, cx));
        shell.read_with(cx, |s, _| s.pane().figure().cloned().unwrap())
    };
    let theme = shell.read_with(cx, |s, _| s.theme);
    let fresh = cx.update(|_, cx| cx.new(|cx| Viewer::new(Source::Raster(root.join("Vue.png")), theme, cx)));
    assert_eq!(fresh.read_with(cx, |v, _| v.status()), Some("Chargement…"));
    let picture = show(Source::Raster(root.join("Vue.png")), cx);
    settle(cx);
    assert_eq!(picture.read_with(cx, |v, _| v.status()), Some("Image illisible"));
    let drawing = show(Source::File(root.join("absent.svg"), None), cx);
    settle(cx);
    assert_eq!(drawing.read_with(cx, |v, _| v.status()), Some("Ce dessin ne peut pas être lu"));
}

/// The button of an SVG enlarged from a note offers that file, not the note under it.
#[gpui::test]
fn an_enlarged_svg_is_shared_from_its_button(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "picture-share");
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120"><rect width="240" height="120" fill="#3875c9"/></svg>"##;
    fs::write(root.join("Plan.svg"), svg).unwrap();
    fs::write(root.join("Note.md"), "![](Plan.svg)\n").unwrap();
    watch(cx);
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("Note.md"), window, cx);
        s.show_figure(Source::File(root.join("Plan.svg"), None), window, cx);
    });
    settle(cx);
    let press = |cx: &mut Cx| {
        let share = cx.debug_bounds("v-share").expect("the button").center();
        cx.simulate_click(share, gpui::Modifiers::none());
        settle(cx);
        assert_eq!(shell.read_with(cx, |s, cx| s.menu_groups(cx).concat().len()), 2);
    };
    press(cx);
    cx.simulate_keystrokes("home enter");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some(svg));
    press(cx);
    cx.simulate_keystrokes("home down enter");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(root.join("Plan copie.svg")));
    settle(cx);
    assert_eq!(fs::read_to_string(root.join("Plan copie.svg")).unwrap(), svg);
}

/// "Edit on the canvas" puts the diagram beside its note, whatever folder the tree has chosen.
#[gpui::test]
fn a_diagram_made_from_a_note_goes_beside_it(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "picture-beside");
    for dir in ["Ici", "Ailleurs"] {
        fs::create_dir(root.join(dir)).unwrap();
    }
    fs::write(root.join("Ici/Note.md"), "# Note\n").unwrap();
    watch(cx);
    shell.update_in(cx, |s, window, cx| {
        s.show_panel(crate::views::nav::Mode::Tree, Panel::Split, cx);
        s.open(&root.join("Ici/Note.md"), window, cx);
        s.nav.set_sel(Some(root.join("Ailleurs")));
        assert_eq!(s.nav.target_dir(), Some(root.join("Ailleurs")));
        s.mermaid_to_canvas("sequenceDiagram\nA->>B: hi", window, cx);
    });
    settle(cx);
    let made = shell.read_with(cx, |s, _| s.pane().file_path().cloned()).unwrap();
    assert_eq!(made.parent(), Some(root.join("Ici").as_path()), "{made:?}");
}

/// A diagram that cannot be saved keeps its place, and its message, when a table or a list is asked for.
#[cfg(unix)]
#[gpui::test]
fn a_diagram_not_saved_says_so_until_it_is(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let (root, shell, cx, _config) = start(cx, "picture-unsaved");
    let dir = root.join("Dessins");
    fs::create_dir(&dir).unwrap();
    let mut diagram = Diagram::default();
    diagram.add_shape(diagram::Form::Rect, 20., 20., 120., 60.);
    fs::write(dir.join("Plan.svg"), diagram.to_svg(diagram::COLORS[0])).unwrap();
    fs::write(root.join("Data.csv"), "a,b\n1,2\n").unwrap();
    fs::write(root.join("Liste.base"), "views: [{order: [file.name]}]\n").unwrap();
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&dir.join("Plan.svg"), window, cx));
    settle(cx);
    let canvas = shell.read_with(cx, |s, _| s.pane().drawing().unwrap().clone());
    diagram.add_shape(diagram::Form::Ellipse, 200., 30., 80., 80.);
    canvas.update(cx, |c, cx| assert!(c.replace(diagram.clone(), cx)));
    let mode = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    shell.update(cx, |s, _| s.pane_mut().canvas_dirty = true);
    let mut told = Vec::new();
    for name in ["Data.csv", "Liste.base"] {
        shell.update(cx, |s, cx| {
            s.toasts.clear();
            s.load_note(&root.join(name), cx);
            told.push((name, s.pane().drawing().is_some(), s.told(Tone::Failed, "Plan.svg")));
        });
    }
    mode(0o755);
    assert_eq!(told, [("Data.csv", true, true), ("Liste.base", true, true)]);
}
