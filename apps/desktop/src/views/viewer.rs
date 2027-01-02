use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use gpui::{
    App, Asset, Bounds, ContentMask, Context, Corners, CursorStyle, FocusHandle, Focusable, Image, ImageFormat,
    ImgResourceLoader, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, RenderImage, Resource, ScrollEvent,
    Window, canvas, div, fill, point, prelude::*, px,
};
use resvg::usvg;

use crate::{
    ui::theme::Theme,
    ui::widgets::{button, tip},
    views::canvas::{Cancel, Down, Left, Right, Up, ZoomFit, ZoomIn, ZoomOut},
};
use logic::lang::tr;
use logic::zoom;
use platform::figure;
use platform::svg;

pub enum ViewerEvent {
    ToCanvas(String),
}

impl gpui::EventEmitter<ViewerEvent> for Viewer {}

const TILE: u32 = 512;
const KEPT: usize = 64;
const FLYING: usize = 8;
const ZOOM: zoom::Limits = zoom::Limits::new(0.05, 8.);

struct Doc {
    tree: usvg::Tree,
    id: u64,
}

impl Doc {
    fn size(&self) -> (f32, f32) {
        (self.tree.size().width(), self.tree.size().height())
    }
}

#[derive(Clone, Hash, PartialEq)]
pub enum Source {
    File(PathBuf, Option<SystemTime>),
    Mermaid(String),
    Formula(String, bool),
    Raster(PathBuf),
}

const FORMULA: f32 = 24.;

#[derive(Clone, Hash, PartialEq)]
struct Load {
    source: Source,
    look: figure::Look,
}

impl Asset for Load {
    type Source = Self;
    type Output = Option<Arc<Doc>>;

    #[allow(clippy::manual_async_fn)]
    fn load(load: Self, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let svg = match &load.source {
                Source::File(path, _) => svg::readable(&std::fs::read_to_string(path).ok()?, load.look.dark),
                Source::Mermaid(text) => figure::mermaid(text, &load.look).ok()?,
                Source::Formula(text, display) => {
                    let ink = |i: usize| u8::from_str_radix(load.look.text.get(i..i + 2)?, 16).ok();
                    figure::latex(text, *display, [ink(1)?, ink(3)?, ink(5)?], FORMULA)?.0
                }
                Source::Raster(_) => return None,
            };
            let tree = svg::parse(&svg, load.look.fonts)?;
            let mut hasher = DefaultHasher::new();
            load.hash(&mut hasher);
            Some(Arc::new(Doc { tree, id: hasher.finish() }))
        }
    }
}

#[derive(Clone)]
struct Tile {
    doc: Arc<Doc>,
    level: Option<i32>,
    x: u32,
    y: u32,
    bg: [u8; 3],
}

impl Hash for Tile {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.doc.id, self.level, self.x, self.y, self.bg).hash(state);
    }
}

impl PartialEq for Tile {
    fn eq(&self, other: &Self) -> bool {
        (self.doc.id, self.level, self.x, self.y, self.bg) == (other.doc.id, other.level, other.x, other.y, other.bg)
    }
}

fn scale_of(level: i32) -> f32 {
    2f32.powf(level as f32 / 4.)
}

fn overview(doc: &Doc) -> f32 {
    let (w, h) = doc.size();
    svg::scale_for(w, h, (1024. / w.max(h).max(1.)).min(1.))
}

impl Asset for Tile {
    type Source = Self;
    type Output = Option<Arc<Image>>;

    #[allow(clippy::manual_async_fn)]
    fn load(tile: Self, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let (w, h) = tile.doc.size();
            let (scale, region) = match tile.level {
                Some(level) => {
                    let scale = scale_of(level);
                    let (x, y) = (tile.x * TILE, tile.y * TILE);
                    let right = (w * scale).ceil() as u32;
                    let bottom = (h * scale).ceil() as u32;
                    (scale, (x, y, TILE.min(right.saturating_sub(x)), TILE.min(bottom.saturating_sub(y))))
                }
                None => {
                    let scale = overview(&tile.doc);
                    (scale, (0, 0, (w * scale).ceil() as u32, (h * scale).ceil() as u32))
                }
            };
            let bytes = svg::bmp(&tile.doc.tree, scale, region, tile.bg)?;
            Some(Arc::new(Image::from_bytes(ImageFormat::Bmp, bytes)))
        }
    }
}

pub struct Viewer {
    focus: FocusHandle,
    source: Source,
    theme: Theme,
    doc: Option<(Load, Arc<Doc>)>,
    picture: Option<Arc<RenderImage>>,
    failed: bool,
    waiting: Option<Load>,
    pan: (f32, f32),
    zoom: f32,
    fit: bool,
    drag: Option<Point<Pixels>>,
    bounds: Bounds<Pixels>,
    tiles: VecDeque<Tile>,
    flying: Vec<Tile>,
    export_at: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
}

impl Focusable for Viewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Viewer {
    pub fn new(source: Source, theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            source,
            theme,
            doc: None,
            picture: None,
            failed: false,
            waiting: None,
            pan: (0., 0.),
            zoom: 1.,
            fit: true,
            drag: None,
            bounds: Bounds::default(),
            tiles: VecDeque::new(),
            flying: Vec::new(),
            export_at: Default::default(),
        }
    }

    pub fn edit_on_canvas(&mut self, cx: &mut Context<Self>) {
        if let Source::Mermaid(text) = &self.source {
            cx.emit(ViewerEvent::ToCanvas(text.clone()));
        }
    }

    pub fn export_button(&self) -> Option<Bounds<Pixels>> {
        self.export_at.get()
    }

    pub fn file(&self) -> Option<&Path> {
        match &self.source {
            Source::File(path, _) => Some(path),
            _ => None,
        }
    }

    pub fn status(&self) -> Option<&'static str> {
        let shown = self.doc.is_some() || self.picture.is_some();
        match (&self.source, self.failed) {
            _ if shown => None,
            (Source::Raster(_), true) => Some(tr("Unreadable image", "Image illisible")),
            (Source::Raster(_), false) => Some(tr("Loading…", "Chargement…")),
            (_, true) => Some(tr("This drawing cannot be read", "Ce dessin ne peut pas être lu")),
            (_, false) => Some(tr("Drawing…", "Dessin en cours…")),
        }
    }

    pub fn sync(&mut self, theme: Theme) {
        self.theme = theme;
    }

    #[cfg(test)]
    pub fn state(&self) -> (bool, bool, f32, (f32, f32)) {
        (self.doc.is_some() || self.picture.is_some(), self.failed, self.zoom, self.pan)
    }

    #[cfg(test)]
    pub fn origin(&self) -> Point<Pixels> {
        self.bounds.origin
    }

    fn bg(&self) -> [u8; 3] {
        crate::ui::theme::rgb8(self.theme.bg)
    }

    fn zoom_at(&mut self, zoom: f32, (mx, my): (f32, f32), cx: &mut Context<Self>) {
        (self.zoom, self.pan) = zoom::zoom_at(self.zoom, self.pan, zoom, ZOOM, (mx, my));
        cx.notify();
    }

    fn zoom_by(&mut self, by: f32, cx: &mut Context<Self>) {
        let middle = (f32::from(self.bounds.size.width) / 2., f32::from(self.bounds.size.height) / 2.);
        self.zoom_at(self.zoom * by, middle, cx);
    }

    fn nudge(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        self.pan = (self.pan.0 + dx * 80., self.pan.1 + dy * 80.);
        cx.notify();
    }

    fn scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = e.delta.pixel_delta(px(26.));
        if e.modifiers.secondary(cx) {
            let o = self.bounds.origin;
            let at = (f32::from(e.position.x - o.x), f32::from(e.position.y - o.y));
            self.zoom_at(zoom::wheel(self.zoom, f32::from(delta.y)), at, cx);
        } else {
            self.nudge(f32::from(delta.x) / 80., f32::from(delta.y) / 80., cx);
        }
    }

    fn frame(&mut self, (w, h): (f32, f32)) {
        let (bw, bh) = (f32::from(self.bounds.size.width), f32::from(self.bounds.size.height));
        let margin = 24.;
        self.zoom = ((bw - 2. * margin) / w.max(1.)).clamp(ZOOM.min, 1.);
        let top = if h * self.zoom + 2. * margin <= bh { (bh - h * self.zoom) / 2. } else { margin };
        self.pan = ((bw - w * self.zoom) / 2., top);
    }

    fn document(&mut self, window: &mut Window, cx: &mut App) -> Option<Arc<Doc>> {
        if let Source::File(path, stamp) = &mut self.source {
            *stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        }
        let load = Load { source: self.source.clone(), look: crate::ui::theme::look(&self.theme) };
        if let Some(running) = self.waiting.clone().filter(|running| *running != load) {
            if window.use_asset::<Load>(&running, cx).is_none() {
                return self.doc.as_ref().map(|(_, doc)| doc.clone());
            }
            cx.remove_asset::<Load>(&running);
            self.waiting = None;
        }
        if self.doc.as_ref().is_none_or(|(have, _)| *have != load) {
            match window.use_asset::<Load>(&load, cx) {
                Some(Some(doc)) => {
                    if let Some((old, _)) = self.doc.take() {
                        cx.remove_asset::<Load>(&old);
                    }
                    self.doc = Some((load, doc));
                    (self.failed, self.waiting) = (false, None);
                }
                Some(None) => {
                    cx.remove_asset::<Load>(&load);
                    self.failed = self.doc.is_none();
                }
                None => self.waiting = Some(load),
            }
        }
        self.doc.as_ref().map(|(_, doc)| doc.clone())
    }

    fn picture(&mut self, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
        let Source::Raster(path) = &self.source else { return None };
        crate::ui::pictures::seen(path, cx);
        match window.use_asset::<ImgResourceLoader>(&Resource::Path(path.clone().into()), cx) {
            Some(Ok(image)) => (self.picture, self.failed) = (Some(image), false),
            Some(Err(_)) => self.failed = self.picture.is_none(),
            None => {}
        }
        self.picture.clone()
    }

    fn tile(&mut self, tile: Tile, window: &mut Window, cx: &mut App) -> Option<Arc<gpui::RenderImage>> {
        match self.tiles.iter().position(|t| *t == tile) {
            Some(i) => {
                let t = self.tiles.remove(i).unwrap();
                self.tiles.push_back(t);
            }
            None if self.flying.len() >= FLYING => return None,
            None => {
                self.tiles.push_back(tile.clone());
                self.flying.push(tile.clone());
            }
        }
        let image = window.use_asset::<Tile>(&tile, cx)??;
        image.use_render_image(window, cx)
    }

    fn landed(&mut self, window: &mut Window, cx: &mut App) {
        let flying = std::mem::take(&mut self.flying);
        self.flying = flying.into_iter().filter(|t| window.use_asset::<Tile>(t, cx).is_none()).collect();
    }

    fn forget(&mut self, window: &mut Window, cx: &mut App) {
        while self.tiles.len() > KEPT {
            let tile = self.tiles.pop_front().unwrap();
            self.flying.retain(|t| *t != tile);
            if let Some(Some(image)) = window.get_asset::<Tile>(&tile, cx) {
                if let Some(render) = image.clone().get_render_image(window, cx) {
                    window.drop_image(render).ok();
                }
                image.remove_asset(cx);
            }
            cx.remove_asset::<Tile>(&tile);
        }
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.bounds = bounds;
        let t = self.theme;
        let picture = matches!(self.source, Source::Raster(_)).then(|| self.picture(window, cx));
        let doc = match picture {
            Some(_) => None,
            None => match self.document(window, cx) {
                Some(doc) => Some(doc),
                None => return,
            },
        };
        self.landed(window, cx);
        let (w, h) = match (&doc, &picture) {
            (Some(doc), _) => doc.size(),
            (None, Some(Some(image))) => {
                let size = image.size(0);
                (size.width.0 as f32, size.height.0 as f32)
            }
            _ => return,
        };
        if std::mem::take(&mut self.fit) {
            self.frame((w, h));
        }
        let o = bounds.origin;
        let (pan, zoom) = (self.pan, self.zoom);
        let at = move |x: f32, y: f32| point(o.x + px(pan.0 + x * zoom), o.y + px(pan.1 + y * zoom));
        let whole = Bounds::from_corners(at(0., 0.), at(w, h));
        window.paint_quad(fill(whole, t.bg).border_widths(px(1.)).border_color(t.border));
        let Some(doc) = doc else {
            if let Some(Some(image)) = picture {
                window.paint_image(whole, whole, Corners::default(), image, 0, false).ok();
            }
            return;
        };
        let bg = self.bg();
        let base = Tile { doc: doc.clone(), level: None, x: 0, y: 0, bg };
        if let Some(image) = self.tile(base, window, cx) {
            window.paint_image(whole, whole, Corners::default(), image, 0, false).ok();
        }
        let level = ((zoom * window.scale_factor()).log2() * 4.).ceil() as i32;
        let scale = scale_of(level);
        let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let unit = |v: f32, pan: f32| (v - pan) / zoom;
        let cell = |u: f32| (u * scale / TILE as f32).floor().max(0.) as u32;
        let (cols, rows) = ((w * scale / TILE as f32).ceil() as u32, (h * scale / TILE as f32).ceil() as u32);
        let (x0, x1) = (cell(unit(0., pan.0)), cell(unit(bw, pan.0)).min(cols.saturating_sub(1)));
        let (y0, y1) = (cell(unit(0., pan.1)), cell(unit(bh, pan.1)).min(rows.saturating_sub(1)));
        let side = TILE as f32 / scale;
        for y in y0..=y1.max(y0) {
            for x in x0..=x1.max(x0) {
                if x >= cols || y >= rows {
                    continue;
                }
                let tile = Tile { doc: doc.clone(), level: Some(level), x, y, bg };
                if let Some(image) = self.tile(tile, window, cx) {
                    let (ux, uy) = (x as f32 * side, y as f32 * side);
                    let cell = Bounds::from_corners(at(ux, uy), at((ux + side).min(w), (uy + side).min(h)));
                    window.paint_image(cell, cell, Corners::default(), image, 0, false).ok();
                }
            }
        }
        self.forget(window, cx);
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        self.picture(window, cx);
        let this = cx.entity();
        let drawing = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    this.update(cx, |viewer, cx| viewer.paint(bounds, window, cx))
                })
            },
        )
        .size_full();
        let percent = format!("{} %", (self.zoom * 100.).round());
        let zoom = div()
            .absolute()
            .bottom_3()
            .right_3()
            .p(px(2.))
            .flex()
            .items_center()
            .rounded(t.large())
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .occlude()
            .child(
                button("v-zoom-out", "minimize.svg", false, t)
                    .tooltip(tip(tr("Zoom out", "Dézoomer"), "-".into(), t))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_by(0.8, cx))),
            )
            .child(
                div()
                    .id("v-zoom-fit")
                    .w(px(52.))
                    .text_center()
                    .text_size(t.font_small())
                    .text_color(t.soft)
                    .cursor_pointer()
                    .child(percent)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.fit = true;
                        cx.notify();
                    })),
            )
            .child(
                button("v-zoom-in", "plus.svg", false, t)
                    .tooltip(tip(tr("Zoom in", "Zoomer"), "+".into(), t))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_by(1.25, cx))),
            )
            .when(matches!(self.source, Source::File(..)), |d| {
                let export_at = self.export_at.clone();
                d.child(
                    button("v-share", "export.svg", false, t)
                        .debug_selector(|| "v-share".into())
                        .tooltip(tip(
                            tr("Share / Export", "Partager / Exporter"),
                            crate::ui::keys::of(cx, &crate::actions::ShareDocument),
                            t,
                        ))
                        .child(
                            canvas(move |bounds, _, _| export_at.set(Some(bounds)), |_, _, _, _| {})
                                .absolute()
                                .size_full(),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            window.dispatch_action(Box::new(crate::actions::ShareDocument), cx)
                        })),
                )
            });
        let edit = matches!(&self.source, Source::Mermaid(text) if logic::mermaid::kind(text).is_some()).then(|| {
            div()
                .absolute()
                .top_3()
                .left_3()
                .p(px(2.))
                .rounded(t.large())
                .bg(t.panel)
                .border_1()
                .border_color(t.border)
                .occlude()
                .child(
                    button("v-to-canvas", "pencil.svg", false, t)
                        .debug_selector(|| "v-to-canvas".into())
                        .tooltip(tip(tr("Edit on the canvas", "Modifier sur le canevas"), String::new(), t))
                        .on_click(cx.listener(|this, _, _, cx| this.edit_on_canvas(cx))),
                )
        });
        let note = |text: &'static str| {
            div().absolute().inset_0().flex().items_center().justify_center().text_color(t.soft).child(text)
        };
        let status = self.status().map(note);
        div()
            .id("viewer")
            .size_full()
            .relative()
            .key_context(crate::ui::keys::context::CANVAS)
            .track_focus(&self.focus)
            .bg(t.bg)
            .rounded(t.sheet())
            .cursor(if self.drag.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_by(1.25, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_by(0.8, cx)))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| {
                this.fit = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.nudge(1., 0., cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.nudge(-1., 0., cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.nudge(0., 1., cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.nudge(0., -1., cx)))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.propagate()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.drag = Some(e.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let Some(last) = this.drag else { return };
                if !e.dragging() {
                    this.drag = None;
                    return cx.notify();
                }
                this.pan.0 += f32::from(e.position.x - last.x);
                this.pan.1 += f32::from(e.position.y - last.y);
                this.drag = Some(e.position);
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag = None;
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(Self::scroll))
            .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, _, cx| {
                let k = &e.keystroke;
                if k.modifiers.secondary(cx) || k.modifiers.alt {
                    return;
                }
                match k.key_char.as_deref() {
                    Some("+" | "=") => this.zoom_by(1.25, cx),
                    Some("-") => this.zoom_by(0.8, cx),
                    Some("0") => {
                        this.fit = true;
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .child(drawing)
            .children(status)
            .children(edit)
            .child(zoom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_double_every_four() {
        assert_eq!(scale_of(0), 1.);
        assert_eq!(scale_of(4), 2.);
        assert!((scale_of(-4) - 0.5).abs() < 1e-6);
    }
}
