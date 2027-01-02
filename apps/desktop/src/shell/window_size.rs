use super::*;

const FIRST: Size<Pixels> = size(px(860.), px(720.));
pub(super) const LEAST: Size<Pixels> = size(px(360.), px(240.));
pub(super) const SETTLED: Duration = Duration::from_millis(500);

pub(super) struct WindowSize {
    known: Size<Pixels>,
    waits: Option<(Size<Pixels>, Task<()>)>,
}

impl WindowSize {
    pub(super) fn new(window: &Window) -> Self {
        Self { known: window.viewport_size(), waits: None }
    }
}

fn own_size(window: &Window) -> Option<Size<Pixels>> {
    (!window.is_maximized() && !window.is_fullscreen()).then(|| window.viewport_size())
}

impl Shell {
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

    pub(super) fn keep_size(&mut self, window: Option<&Window>) {
        let Some((size, wait)) = self.window_size.waits.take() else { return };
        wait.detach();
        if let Some(size) = window.map_or(Some(size), own_size) {
            self.window_size.known = size;
            self.nav.keep_window((f32::from(size.width), f32::from(size.height)));
        }
    }
}

pub(super) fn opening_bounds(cx: &App) -> Bounds<Pixels> {
    let size_of = |display: std::rc::Rc<dyn gpui::PlatformDisplay>| display.visible_bounds().size;
    let screen = largest(cx.primary_display().map(size_of), cx.displays().into_iter().map(size_of));
    Bounds::centered(None, opening_size(&config::load(config::File::Layout), screen), cx)
}

pub(super) fn largest(
    primary: Option<Size<Pixels>>,
    screens: impl Iterator<Item = Size<Pixels>>,
) -> Option<Size<Pixels>> {
    primary.or_else(|| screens.map(|s| s.width.max(s.height) * 2.).max().map(|side| size(side, side)))
}

pub(super) fn opening_size(layout: &str, screen: Option<Size<Pixels>>) -> Size<Pixels> {
    match (logic::dock::parse(layout).window, screen) {
        (Some((width, height)), Some(screen)) => size(px(width), px(height)).min(&screen).max(&LEAST),
        _ => FIRST,
    }
}
