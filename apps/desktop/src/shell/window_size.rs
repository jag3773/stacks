//! The size of the window, kept from one launch to the next in the `layout` file (`logic::dock`), which `Nav` writes.
//! Neither its place, nor full screen, nor a maximised window is kept.

use super::*;

/// The size at a first launch.
const FIRST: Size<Pixels> = size(px(860.), px(720.));
/// The smallest size of the window.
pub(super) const LEAST: Size<Pixels> = size(px(360.), px(240.));
/// How long the size stays the same before it is written: a border being dragged gives a new one at each pixel.
pub(super) const SETTLED: Duration = Duration::from_millis(500);

pub(super) struct WindowSize {
    /// The size written last, or the one the window opened with.
    known: Size<Pixels>,
    /// Another one, and the wait before it is written.
    waits: Option<(Size<Pixels>, Task<()>)>,
}

impl WindowSize {
    pub(super) fn new(window: &Window) -> Self {
        Self { known: window.viewport_size(), waits: None }
    }
}

/// The size to come back to: none while the window fills the screen. It is the one of the content, which a window
/// is opened with: `window_bounds` counts the title bar of macOS too, and the window would grow at each launch.
fn own_size(window: &Window) -> Option<Size<Pixels>> {
    (!window.is_maximized() && !window.is_fullscreen()).then(|| window.viewport_size())
}

impl Shell {
    /// The window moved or changed size: a new size is written once it stays.
    pub(super) fn follow_size(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(size) = own_size(window).filter(|size| *size != self.window_size.known) else {
            self.window_size.waits = None;
            return;
        };
        if self.window_size.waits.as_ref().is_some_and(|(waiting, _)| *waiting == size) {
            return;
        }
        let wait = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SETTLED).await;
            this.update_in(cx, |this, window, _| this.keep_size(Some(window))).ok();
        });
        self.window_size.waits = Some((size, wait));
    }

    /// Writes the size that waits, if one does: it stayed, or the window goes. The window is asked again, since some
    /// systems give it the size of the screen before they say that it is full screen; an app that quits has none to ask.
    pub(super) fn keep_size(&mut self, window: Option<&Window>) {
        let Some((size, wait)) = self.window_size.waits.take() else { return };
        // It may be what runs this.
        wait.detach();
        if let Some(size) = window.map_or(Some(size), own_size) {
            self.window_size.known = size;
            self.nav.keep_window((f32::from(size.width), f32::from(size.height)));
        }
    }
}

/// Where the window opens: at the size it had, in the middle of the screen.
pub(super) fn opening_bounds(cx: &App) -> Bounds<Pixels> {
    let size_of = |display: std::rc::Rc<dyn gpui::PlatformDisplay>| display.visible_bounds().size;
    let screen = largest(cx.primary_display().map(size_of), cx.displays().into_iter().map(size_of));
    Bounds::centered(None, opening_size(&config::load(config::File::Layout), screen), cx)
}

/// The largest size the window may open at: the primary screen. Wayland names none, and gpui then gives each screen as
/// its mode over a whole scale, unturned: 2560 by 1440 at 125 % is 2048 by 1152, said to be 1280 by 720. The whole
/// scale is the real one rounded up, so twice the longest side, both ways, is never under the real screen (down to a
/// scale of 50 %), and still bounds a size that a hand made absurd.
pub(super) fn largest(
    primary: Option<Size<Pixels>>,
    screens: impl Iterator<Item = Size<Pixels>>,
) -> Option<Size<Pixels>> {
    primary.or_else(|| screens.map(|s| s.width.max(s.height) * 2.).max().map(|side| size(side, side)))
}

/// The size `layout` gives, which may come from another screen or from a hand: never smaller than the smallest
/// window, nor larger than `screen`, which `largest` gives. Without a screen to compare it with, the first size.
pub(super) fn opening_size(layout: &str, screen: Option<Size<Pixels>>) -> Size<Pixels> {
    match (logic::dock::parse(layout).window, screen) {
        (Some((width, height)), Some(screen)) => size(px(width), px(height)).min(&screen).max(&LEAST),
        _ => FIRST,
    }
}
