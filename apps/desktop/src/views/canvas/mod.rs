mod chrome;
mod edit;
mod inspector;
mod mouse;
mod paint;
mod render;

use std::ops::Range;

const UNDO_DEPTH: usize = 100;

const ZOOM: zoom::Limits = zoom::Limits::new(0.2, 4.);

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PathBuilder, Pixels, Point, ScrollEvent, SharedString, StrikethroughStyle, TextAlign, TextRun,
    UTF16Selection, UnderlineStyle, Window, actions, canvas, div, fill, font, point, prelude::*, px, quad, rgb, size,
    svg,
};

use crate::{
    ui::line::{self as input, Line as Input, To},
    ui::theme::Theme,
    ui::widgets::{button, tip},
};
use logic::diagram::{self, Anchor, Cmd, Diagram, End, Form, Route, Slot};
use logic::lang::tr;
use logic::library::{self, Preset};
use logic::relation::Relation;
use logic::richtext::{self, Span};
use logic::undo::History;
use logic::zoom;
use store::keep::Seen;

actions!(
    canvas,
    [
        ZoomIn, ZoomOut, ZoomFit, Erase, EraseNext, Duplicate, SelectAll, Undo, Redo, Confirm, Cancel, Left, Right, Up,
        Down, SelectUp, SelectDown, Paste, NextText
    ]
);

pub enum CanvasEvent {
    Changed,
    Template(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Select,
    Shape(Form),
    Link(Relation),
    Preset(usize),
}

const TOOLS: [(Tool, &str, &str); 14] = [
    (Tool::Select, "d-select.svg", "v"),
    (Tool::Shape(Form::Rect), "d-rect.svg", "r"),
    (Tool::Shape(Form::Round), "d-round.svg", "u"),
    (Tool::Shape(Form::Ellipse), "d-ellipse.svg", "o"),
    (Tool::Shape(Form::Diamond), "d-diamond.svg", "d"),
    (Tool::Shape(Form::Cylinder), "d-cylinder.svg", "c"),
    (Tool::Shape(Form::Actor), "d-actor.svg", "p"),
    (Tool::Shape(Form::Note), "d-note.svg", "n"),
    (Tool::Shape(Form::Text), "d-text.svg", "t"),
    (Tool::Shape(Form::Package), "d-package.svg", "g"),
    (Tool::Shape(Form::Frame), "d-frame.svg", "f"),
    (Tool::Shape(Form::Lane), "d-lane.svg", "w"),
    (Tool::Link(Relation::Navigable), "d-arrow.svg", "a"),
    (Tool::Link(Relation::Association), "d-line.svg", "l"),
];

fn head_icon(head: diagram::Head) -> (&'static str, bool) {
    use diagram::Head::*;
    match head {
        None => ("d-rel-association.svg", true),
        Arrow => ("d-rel-navigable.svg", true),
        Triangle => ("d-rel-generalization.svg", true),
        Diamond => ("d-rel-aggregation.svg", false),
        DiamondFull => ("d-rel-composition.svg", false),
        Cross => ("d-rel-nonnavigable.svg", true),
        Ball => ("d-rel-ball.svg", true),
        Socket => ("d-rel-socket.svg", true),
        TriangleFull => ("d-rel-sync.svg", true),
        Dot => ("d-rel-lost.svg", true),
    }
}

fn route_icon(route: Route) -> &'static str {
    match route {
        Route::Elbow => "d-route.svg",
        Route::Straight => "d-line.svg",
        Route::Curve => "d-route-curve.svg",
    }
}

fn tool_label(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => tr("Select", "Sélection"),
        Tool::Shape(Form::Rect) => "Rectangle",
        Tool::Shape(Form::Round) => tr("Rounded rectangle", "Rectangle arrondi"),
        Tool::Shape(Form::Ellipse) => "Ellipse",
        Tool::Shape(Form::Diamond) => tr("Diamond", "Losange"),
        Tool::Shape(Form::Cylinder) => tr("Cylinder (a database)", "Cylindre (une base de données)"),
        Tool::Shape(Form::Actor) => tr("Person (an actor)", "Personnage (un acteur)"),
        Tool::Shape(Form::Note) => "Note",
        Tool::Shape(Form::Text) => tr("Text", "Texte"),
        Tool::Shape(Form::Package) => tr("Package (holds shapes)", "Paquetage (contient des formes)"),
        Tool::Shape(Form::Frame) => tr(
            "Frame: a system boundary, a composite state (holds shapes)",
            "Cadre : frontière d'un système, état composite (contient des formes)",
        ),
        Tool::Shape(Form::Lane) => tr("Swimlane (holds shapes)", "Couloir (contient des formes)"),
        Tool::Shape(Form::Branch) => tr("N-ary association (a small diamond)", "Association n-aire (un petit losange)"),
        Tool::Shape(_) => "",
        Tool::Link(Relation::Association) => tr("Line", "Trait"),
        Tool::Link(Relation::Navigable) => tr("Arrow", "Flèche"),
        Tool::Link(relation) => relation.name(),
        Tool::Preset(i) => library::presets().get(i).map_or("", |p| p.name),
    }
}

fn tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Shape(Form::Rect) => "Rectangle",
        Tool::Shape(Form::Round) => tr("Rounded rectangle", "Rectangle arrondi"),
        Tool::Shape(Form::Ellipse) => "Ellipse",
        Tool::Shape(Form::Diamond) => tr("Diamond", "Losange"),
        Tool::Shape(Form::Cylinder) => tr("Cylinder", "Cylindre"),
        Tool::Shape(Form::Actor) => tr("Person", "Personnage"),
        Tool::Shape(Form::Note) => "Note",
        Tool::Shape(Form::Text) => tr("Text", "Texte"),
        Tool::Shape(Form::Package) => tr("Package", "Paquetage"),
        Tool::Shape(Form::Frame) => tr("Frame", "Cadre"),
        Tool::Shape(Form::Lane) => tr("Swimlane", "Couloir"),
        Tool::Shape(Form::Branch) => tr("N-ary association", "Association n-aire"),
        other => tool_label(other),
    }
}

#[derive(Clone)]
struct Placing(Tool, &'static str, Theme, Point<Pixels>);

const NARROW: f32 = 520.;

const DOCK: f32 = 72.;
const TOP: f32 = 52.;

const GHOST: f32 = 28.;

impl Placing {
    fn grabbed(&self, at: Point<Pixels>) -> Self {
        Self(self.0, self.1, self.2, at)
    }

    fn shift(&self) -> (f32, f32) {
        (f32::from(self.3.x) - GHOST / 2., f32::from(self.3.y) - GHOST / 2.)
    }
}

impl Render for Placing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (dx, dy) = self.shift();
        div().child(
            div()
                .ml(px(dx))
                .mt(px(dy))
                .child(button("d-placing", self.1, true, self.2).debug_selector(|| "d-placing".into())),
        )
    }
}

fn usual(tool: Tool) -> (f32, f32) {
    if let Tool::Preset(i) = tool {
        return library::presets().get(i).map_or((140., 60.), |p| (p.w, p.h));
    }
    let Tool::Shape(form) = tool else { return (140., 60.) };
    form.default_size()
}

fn made_by(tool: Tool) -> Option<(Form, Option<Preset>)> {
    match tool {
        Tool::Shape(form) => Some((form, None)),
        Tool::Preset(i) => library::presets().into_iter().nth(i).map(|p| (p.form, Some(p))),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Move { last: (f32, f32), begun: bool },
    Resize { id: u32, fixed: (f32, f32) },
    Marquee { from: (f32, f32), to: (f32, f32) },
    Create { id: u32, from: (f32, f32) },
    Tip { id: u32, to: bool },
    Reorder { id: u32, begun: bool },
    Along { id: u32, slot: Slot, begun: bool },
    Pan { last: Point<Pixels> },
    Text,
}

pub(super) struct Writing {
    id: u32,
    field: Input,
}

pub(super) struct Row {
    start: usize,
    origin: Point<Pixels>,
    shaped: gpui::ShapedLine,
}

impl Row {
    fn end(&self) -> usize {
        self.start + self.shaped.len
    }

    fn x(&self, at: usize) -> Pixels {
        self.origin.x + self.shaped.x_for_index(at - self.start)
    }
}

pub struct Canvas {
    focus: FocusHandle,
    theme: Theme,
    diagram: Diagram,
    pub seen: Seen,
    selected: Vec<u32>,
    tool: Tool,
    drag: Drag,
    pan: (f32, f32),
    zoom: f32,
    fit: bool,
    editing: Option<Writing>,
    rows: Vec<Row>,
    slot: Slot,
    relations: bool,
    shapes: bool,
    hover: Option<u32>,
    from_handle: Option<u32>,
    cursor: usize,
    library_scroll: gpui::ScrollHandle,
    pointer: Option<Point<Pixels>>,
    context: Option<Point<Pixels>>,
    shape_pick: Form,
    link_pick: Relation,
    library: Option<String>,
    history: History<Diagram>,
    hand: CursorStyle,
    bounds: Bounds<Pixels>,
    exported: bool,
    export_at: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    route: Route,
}

impl EventEmitter<CanvasEvent> for Canvas {}

impl Focusable for Canvas {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Canvas {
    pub fn new(diagram: Diagram, seen: Seen, theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            theme,
            diagram,
            seen,
            selected: Vec::new(),
            tool: Tool::Select,
            drag: Drag::None,
            pan: (0., 0.),
            zoom: 1.,
            fit: true,
            editing: None,
            rows: Vec::new(),
            slot: Slot::Middle,
            relations: false,
            shapes: false,
            hover: None,
            from_handle: None,
            cursor: 0,
            library_scroll: gpui::ScrollHandle::new(),
            pointer: None,
            context: None,
            shape_pick: Form::Rect,
            link_pick: Relation::Navigable,
            library: None,
            history: History::capped(UNDO_DEPTH),
            hand: CursorStyle::Arrow,
            bounds: Bounds::default(),
            exported: false,
            export_at: Default::default(),
            route: Route::Elbow,
        }
    }

    #[cfg(test)]
    pub fn tool(&self) -> Tool {
        self.tool
    }

    #[cfg(test)]
    pub fn chrome(&self) -> (bool, bool, bool) {
        (self.shapes, self.relations, self.bar_wanted())
    }

    #[cfg(test)]
    pub fn pointed(&self) -> (Option<u32>, bool) {
        (self.hover, self.context.is_some())
    }

    #[cfg(test)]
    pub fn writing(&self) -> Option<u32> {
        self.writing_id()
    }

    #[cfg(test)]
    pub fn gesture(&self) -> (bool, usize) {
        (self.drag != Drag::None, self.history.len())
    }

    #[cfg(test)]
    pub fn handle_spot(&self, id: u32, side: usize) -> Option<Point<Pixels>> {
        let h = Self::handles(self.diagram.shape(id)?, self.zoom)[side].0;
        Some(self.spot(h.0, h.1))
    }

    #[cfg(test)]
    pub fn drawable_at(&self, at: Point<Pixels>) -> Option<(u32, (f32, f32))> {
        self.handle_at(self.world(at))
    }

    #[cfg(test)]
    pub fn library_query(&self) -> Option<&str> {
        self.library.as_deref()
    }

    #[cfg(test)]
    pub fn drop_preset(&mut self, preset: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.place(Tool::Preset(preset), at, cx);
    }

    #[cfg(test)]
    pub fn start_template(&mut self, template: usize, cx: &mut Context<Self>) {
        cx.emit(CanvasEvent::Template(template));
    }

    pub fn diagram(&self) -> &Diagram {
        &self.diagram
    }

    pub fn enrich(&mut self, cx: &mut Context<Self>) {
        self.remember();
        self.diagram.rich = true;
        self.changed(cx);
    }

    pub fn sync(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn export_button(&self) -> Option<Bounds<Pixels>> {
        self.export_at.get()
    }

    pub fn exported(&mut self, cx: &mut Context<Self>) {
        self.exported = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::ui::widgets::FLASH).await;
            this.update(cx, |this, cx| {
                this.exported = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[cfg(test)]
    pub fn label(&self) -> Option<(&str, Range<usize>)> {
        self.editing.as_ref().map(|w| (w.field.text.as_str(), w.field.selection()))
    }

    #[cfg(test)]
    pub fn spot_of_byte(&self, at: usize) -> Option<Point<Pixels>> {
        let row = self.rows.iter().rev().find(|r| r.start <= at)?;
        Some(point(row.x(at), row.origin.y))
    }

    #[cfg(test)]
    pub fn write_in(&mut self, id: u32, slot: Slot, cx: &mut Context<Self>) {
        self.start_editing_slot(id, slot, cx);
    }

    #[cfg(test)]
    pub fn picked(&self) -> usize {
        self.selected.len()
    }

    #[cfg(test)]
    pub fn selected_ids(&self) -> Vec<u32> {
        self.selected.clone()
    }

    pub fn spot(&self, x: f32, y: f32) -> Point<Pixels> {
        let o = self.bounds.origin;
        point(o.x + px(self.pan.0 + x * self.zoom), o.y + px(self.pan.1 + y * self.zoom))
    }

    fn world(&self, at: Point<Pixels>) -> (f32, f32) {
        let o = self.bounds.origin;
        ((f32::from(at.x - o.x) - self.pan.0) / self.zoom, (f32::from(at.y - o.y) - self.pan.1) / self.zoom)
    }

    fn ink(&self, color: u8) -> Hsla {
        match color {
            0 => self.theme.text,
            i => crate::ui::theme::legible(
                rgb(diagram::COLORS[i as usize % diagram::COLORS.len()]).into(),
                self.theme.bg,
            ),
        }
    }

    pub fn replace(&mut self, diagram: Diagram, cx: &mut Context<Self>) -> bool {
        if self.drag != Drag::None || self.editing.is_some() {
            return false;
        }
        self.remember();
        self.diagram = diagram;
        let diagram = &self.diagram;
        self.selected.retain(|id| diagram.shape(*id).is_some() || diagram.link(*id).is_some());
        self.hover = None;
        cx.notify();
        true
    }

    fn remember(&mut self) {
        self.history.record(self.diagram.clone());
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.diagram.normalise();
        cx.emit(CanvasEvent::Changed);
        cx.notify();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(diagram) = self.history.undo() {
            self.history.undone(std::mem::replace(&mut self.diagram, diagram));
            self.restored(cx);
        }
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(diagram) = self.history.redo() {
            self.history.redone(std::mem::replace(&mut self.diagram, diagram));
            self.restored(cx);
        }
    }

    fn restored(&mut self, cx: &mut Context<Self>) {
        (self.editing, self.drag, self.slot) = (None, Drag::None, Slot::Middle);
        self.selected.clear();
        self.changed(cx);
    }

    const RELATIONS: &str = "k";
    const NARY: &str = "y";
    const LIBRARY: &str = "s";

    pub(super) fn toggle_library(&mut self, cx: &mut Context<Self>) {
        self.shapes = false;
        self.relations = false;
        self.library = if self.library.is_some() { None } else { Some(String::new()) };
        cx.notify();
    }

    pub(super) fn choose_preset(&mut self, preset: usize, cx: &mut Context<Self>) {
        let wrapper = library::presets().into_iter().nth(preset).filter(|p| p.form == Form::Fragment);
        let messages = self.diagram.messages();
        let ids: Vec<u32> = self.selected.iter().copied().filter(|id| messages.contains(id)).collect();
        if let (Some(wrapper), false, true) =
            (wrapper, ids.is_empty(), self.editing.is_none() && self.tool == Tool::Select)
        {
            let mut next = self.diagram.clone();
            if let Some(id) = next.wrap(&ids, wrapper.text) {
                self.remember();
                (self.diagram, self.selected) = (next, vec![id]);
                return self.changed(cx);
            }
        }
        self.set_tool(Tool::Preset(preset), cx);
    }

    pub(super) fn choose_relation(&mut self, relation: Relation, cx: &mut Context<Self>) {
        self.relations = false;
        let links: Vec<u32> = self.selected.iter().copied().filter(|id| self.diagram.link(*id).is_some()).collect();
        if self.editing.is_none() && self.tool == Tool::Select && !links.is_empty() {
            self.remember();
            for id in links {
                if let Some(link) = self.diagram.link_mut(id) {
                    relation.apply(link);
                }
            }
            self.changed(cx);
        } else {
            self.set_tool(Tool::Link(relation), cx);
        }
    }

    fn set_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.stop_editing(cx);
        (self.shapes, self.relations, self.context) = (false, false, None);
        match tool {
            Tool::Shape(form) if form != Form::Text && form != Form::Branch => self.shape_pick = form,
            Tool::Link(relation) => self.link_pick = relation,
            _ => {}
        }
        self.tool = tool;
        self.hand = if tool == Tool::Select { CursorStyle::Arrow } else { CursorStyle::Crosshair };
        cx.notify();
    }
}

impl EntityInputHandler for Canvas {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        self.editing.as_ref().map(|w| w.field.text_utf16(range))
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(self.editing.as_ref().map_or(UTF16Selection { range: 0..0, reversed: false }, |w| w.field.utf16()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editing.as_ref()?.field.marked_utf16()
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(writing) = &mut self.editing {
            writing.field.unmark();
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &mut self.editing {
            Some(writing) => {
                writing.field.commit(range, text);
                self.wrote(cx);
            }
            None => self.typed(text, cx),
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(writing) = &mut self.editing {
            writing.field.compose(range, text, selected);
            self.wrote(cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let at = self.editing.as_ref()?.field.text_utf16(0..range.start).len();
        let row = self.rows.iter().rev().find(|r| r.start <= at)?;
        Some(Bounds::new(point(row.x(at.min(row.end())), row.origin.y), size(px(2.), px(diagram::LINE * self.zoom))))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let byte = self.byte_at(at)?;
        Some(self.editing.as_ref()?.field.text[..byte].encode_utf16().count())
    }
}

pub fn neutral(theme: Theme) -> u32 {
    let [r, g, b] = crate::ui::theme::rgb8(theme.text);
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

#[cfg(test)]
mod ghost_tests {
    use super::*;

    #[test]
    fn the_picture_dragged_is_centred_on_the_pointer_wherever_it_was_taken_hold_of() {
        for grab in [(0., 0.), (14., 14.), (3., 25.), (240., 12.), (600., 30.), (-4., -2.)] {
            let placing = Placing(
                Tool::Select,
                "d-rect.svg",
                crate::ui::theme::Theme::of(
                    &logic::prefs::Prefs::parse("theme=Stacks Light\n"),
                    gpui::WindowAppearance::Light,
                ),
                point(px(grab.0), px(grab.1)),
            );
            let (dx, dy) = placing.shift();
            let (left, top) = (-grab.0 + dx, -grab.1 + dy);
            assert_eq!((left + GHOST / 2., top + GHOST / 2.), (0., 0.), "{grab:?}");
        }
    }

    #[test]
    fn every_head_and_every_route_has_an_icon_the_assets_know() {
        use gpui::AssetSource;
        let icons = diagram::Head::ALL
            .iter()
            .map(|(h, _)| head_icon(*h).0)
            .chain(Route::ALL.iter().map(|(r, _)| route_icon(*r)))
            .chain(["d-reverse.svg"]);
        for icon in icons {
            assert!(crate::ui::assets::Assets.load(icon).unwrap().is_some(), "{icon} is not an asset");
        }
        let mut seen: Vec<&str> = diagram::Head::ALL.iter().map(|(h, _)| head_icon(*h).0).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), diagram::Head::ALL.len());
    }
}
