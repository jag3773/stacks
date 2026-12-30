//! The window opens at the size it had: written once it stops changing, read again, kept inside the screen.

use super::*;
use crate::shell::window_size::{SETTLED, largest, opening_bounds, opening_size};

fn layout() -> String {
    config::load(config::File::Layout)
}

fn wait(cx: &mut gpui::VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

/// The last word of the layout file, which is the size of the window.
fn kept() -> Option<String> {
    layout().split_whitespace().find(|word| word.starts_with("window=")).map(str::to_string)
}

#[gpui::test]
fn the_size_is_written_once_settled_and_read_again(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "window-size");
    let before = layout();
    // A border dragged: a new size at each step, and no file written meanwhile.
    for step in 0..20 {
        cx.simulate_resize(size(px(1000. + step as f32), px(700.)));
        wait(cx, SETTLED / 4);
        assert_eq!(layout(), before, "step {step}");
    }
    wait(cx, SETTLED);
    assert_eq!(layout().trim(), format!("{} window=1019x700", before.trim()));
    // The next window has it, in the middle of the screen as before (1920 by 1080 here).
    let bounds = cx.update(|_, cx| opening_bounds(cx));
    assert_eq!(bounds.size, size(px(1019.), px(700.)));
    assert_eq!(bounds.center(), point(px(960.), px(540.)));
    // The panel is written in the same file: it leaves the size there, and the size leaves the panel.
    shell.update_in(cx, |s, window, cx| {
        s.nav.set_panel(Panel::Rail);
        s.settle_nav(window, cx);
    });
    assert_eq!((kept().as_deref(), layout().contains(" rail ")), (Some("window=1019x700"), true));
    cx.simulate_resize(size(px(900.), px(600.)));
    wait(cx, SETTLED);
    assert_eq!((kept().as_deref(), layout().contains(" rail ")), (Some("window=900x600"), true));
}

/// What a vault or a named layout brings back is the panel, not the size the window had then.
#[gpui::test]
fn another_vault_leaves_the_size_alone(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "window-size-vault");
    cx.simulate_resize(size(px(1000.), px(700.)));
    wait(cx, SETTLED);
    let line = shell.read_with(cx, |s, _| s.nav.line());
    assert!(!line.contains("window="), "{line}");
    shell.update(cx, |s, _| s.nav.restore("tags split 300 0"));
    assert_eq!(layout(), "tags split 300 0 window=1000x700\n");
}

/// Full screen is not a size to come back to; leaving it changes nothing either.
#[gpui::test]
fn full_screen_is_not_kept(cx: &mut TestAppContext) {
    let (_root, _shell, cx, _config) = start(cx, "window-size-full");
    cx.simulate_resize(size(px(1000.), px(700.)));
    wait(cx, SETTLED);
    // The screen's size comes a moment before the window is known to be full screen.
    cx.simulate_resize(size(px(1920.), px(1080.)));
    cx.update(|window, _| window.toggle_fullscreen());
    wait(cx, SETTLED * 2);
    assert!(cx.update(|window, _| window.is_fullscreen()));
    assert_eq!(kept().as_deref(), Some("window=1000x700"));
    cx.update(|window, _| window.toggle_fullscreen());
    cx.simulate_resize(size(px(1000.), px(700.)));
    wait(cx, SETTLED * 2);
    assert_eq!(kept().as_deref(), Some("window=1000x700"));
}

/// The window closed, or the app quit, just after the change: the size is written then.
#[gpui::test]
fn a_size_not_written_yet_is_written_on_the_way_out(cx: &mut TestAppContext) {
    let (_root, _shell, cx, _config) = start(cx, "window-size-out");
    cx.simulate_resize(size(px(1000.), px(700.)));
    assert_eq!(kept(), None);
    assert!(cx.simulate_close());
    assert_eq!(kept().as_deref(), Some("window=1000x700"));
    cx.simulate_resize(size(px(1100.), px(700.)));
    cx.cx.update(|cx| cx.shutdown());
    assert_eq!(kept().as_deref(), Some("window=1100x700"));
}

/// The close button that the app draws, on Linux, asks nothing of the system.
#[gpui::test]
fn the_close_button_writes_it_too(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "window-size-button");
    shell.update(cx, |s, _| s.client = true);
    cx.simulate_resize(size(px(1000.), px(700.)));
    settle(cx);
    let close = cx.debug_bounds("close").unwrap().center();
    cx.simulate_click(close, gpui::Modifiers::none());
    assert_eq!(kept().as_deref(), Some("window=1000x700"));
}

/// The welcome page has a size too, and a first launch keeps the links beside the note.
#[gpui::test]
fn the_welcome_page_keeps_its_size(cx: &mut TestAppContext) {
    let root = TempDir::new("window-size-welcome");
    let _config = isolated_config(&root);
    config::forget(config::File::Layout);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (_shell, cx) = cx.add_window_view(|window, cx| Shell::new(None, Vec::new(), window, cx));
    wait(cx, SETTLED * 2);
    assert_eq!(layout(), "", "the size the window opened with is not a change");
    cx.simulate_resize(size(px(1000.), px(700.)));
    wait(cx, SETTLED);
    let (first, now) = (logic::dock::parse(""), logic::dock::parse(&layout()));
    assert_eq!(now, logic::dock::Layout { window: Some((1000., 700.)), ..first });
}

/// A file edited by hand, another screen, no screen: the window can always be seen and used.
#[test]
fn the_opening_size_is_always_usable() {
    let first = size(px(860.), px(720.));
    let screen = size(px(1440.), px(900.));
    for (word, opens) in [
        ("", first),
        ("window=1000x700", size(px(1000.), px(700.))),
        ("window=1000.5x700", size(px(1000.5), px(700.))),
        // Outside the bounds: the nearest that fits.
        ("window=10x10", size(px(360.), px(240.))),
        ("window=99999x500", size(px(1440.), px(500.))),
        ("window=1e30x1e30", screen),
        // Not a size.
        ("window=0x700", first),
        ("window=-1000x700", first),
        ("window=NaNx700", first),
        ("window=1000xNaN", first),
        ("window=infxinf", first),
        ("window=1e99x700", first),
        ("window=1000", first),
        ("window=x", first),
        ("window=", first),
        ("window=1000x700x3", first),
    ] {
        assert_eq!(opening_size(&format!("tree split 238 0 {word}"), Some(screen)), opens, "{word:?}");
    }
    // The system names no screen: nothing says that the size would fit.
    assert_eq!(opening_size("tree split 238 0 window=5000x4000", None), first);
    // A screen smaller than the smallest window.
    let tiny = Some(size(px(320.), px(200.)));
    assert_eq!(opening_size("tree split 238 0 window=1000x700", tiny), size(px(360.), px(240.)));
}

/// Wayland names no primary screen, and gpui gives each one as its mode over a whole scale: a window as large as the
/// real screen opens at that size again, and one that a hand made absurd does not.
#[test]
fn a_screen_said_smaller_than_it_is_does_not_shrink_the_window() {
    // The mode, the scale, and whether the screen stands on its side, which the mode does not say.
    for (width, height, scale, turned) in [
        (2560., 1440., 1.25, false),
        (2560., 1440., 1.25, true),
        (3840., 2160., 1.5, false),
        (3840., 2160., 1.05, true),
        (2880., 1800., 2., false),
        (1920., 1080., 1., true),
        (1920., 1080., 0.5, false),
    ] {
        let said = size(px(width / f32::ceil(scale)), px(height / f32::ceil(scale)));
        let (w, h) = (f32::floor(width / scale), f32::floor(height / scale));
        let (w, h) = if turned { (h, w) } else { (w, h) };
        // Alone, or beside a smaller one, in any order: the system gives them in none.
        let small = size(px(800.), px(600.));
        for screens in [vec![said], vec![small, said], vec![said, small]] {
            let limit = largest(None, screens.into_iter());
            assert_eq!(
                opening_size(&format!("tree split 238 0 window={w}x{h}"), limit),
                size(px(w), px(h)),
                "{said:?} at {scale}"
            );
            let absurd = opening_size("tree split 238 0 window=1e30x1e30", limit);
            assert!(absurd.width <= said.width * 2. && absurd.height <= said.width * 2., "{absurd:?} on {said:?}");
        }
    }
    // A primary screen is believed, whatever the others are.
    let (primary, other) = (size(px(1440.), px(900.)), size(px(3840.), px(2160.)));
    assert_eq!(largest(Some(primary), [other, primary].into_iter()), Some(primary));
    assert_eq!(largest(None, std::iter::empty()), None);
}

/// No screen at all: the size in the file is left alone, and the window opens as at a first launch.
#[gpui::test]
fn without_a_screen_the_window_opens_at_the_first_size(cx: &mut TestAppContext) {
    let (_root, _shell, cx, _config) = start(cx, "window-size-no-screen");
    cx.simulate_resize(size(px(1000.), px(700.)));
    wait(cx, SETTLED);
    let screen = cx.update(|_, cx| cx.primary_display().unwrap().id());
    cx.cx.simulate_display_removed(screen);
    assert_eq!(cx.update(|_, cx| (cx.displays().len(), opening_bounds(cx).size)), (0, size(px(860.), px(720.))));
    assert_eq!(kept().as_deref(), Some("window=1000x700"));
}
