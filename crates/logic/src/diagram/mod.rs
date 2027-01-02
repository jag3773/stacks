use std::{cell::OnceCell, fmt::Write};

use super::{
    richtext::{self, Span, Style},
    state, uml,
};

mod file;
mod hold;
mod pick;
mod place;
mod route;
mod scene;
mod sequence;
mod shape;
pub use place::{fit, layered};
pub use scene::{Fill, Item, Label};
use sequence::Flow;
pub use shape::head;
use shape::{head_path, head_reach};

pub const COLORS: [u32; 6] = [0x7d8590, 0xe5534b, 0xd98e2b, 0x3fa45b, 0x4a8fe0, 0xa371f7];
pub const GRID: f32 = 10.;
pub const FONT: f32 = 14.;
pub const LINE: f32 = 18.;
const SPREAD: f32 = 18.;
pub const LANE: f32 = 26.;
pub const ROW: f32 = 100.;
pub const PIN: f32 = 14.;
pub const DEPTH: f32 = 12.;
pub const RULE: &str = "---";
pub const VERSION: u32 = 10;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    Rect,
    Round,
    Ellipse,
    Diamond,
    Text,
    Cylinder,
    Actor,
    Note,
    Branch,
    Package,
    Frame,
    Lane,
    Dot,
    Final,
    Terminate,
    Bar,
    Exit,
    Composite,
    Divider,
    Lifeline,
    Fragment,
    Behavior,
    Pin,
    Row,
    Component,
    Node,
}

impl Form {
    pub fn default_size(self) -> (f32, f32) {
        match self {
            Form::Text => (80., LINE),
            Form::Actor => (40., 80.),
            Form::Cylinder => (80., 100.),
            Form::Branch => (40., 40.),
            Form::Package => (220., 150.),
            Form::Frame => (260., 170.),
            Form::Lane => (160., 320.),
            Form::Ellipse | Form::Diamond => (120., 80.),
            Form::Lifeline => (110., 276.),
            Form::Dot => (20., 20.),
            Form::Final => (26., 26.),
            Form::Pin => (14., 14.),
            Form::Bar => (90., 8.),
            Form::Exit | Form::Terminate => (24., 24.),
            Form::Divider => (200., 10.),
            Form::Composite | Form::Node => (300., 200.),
            Form::Row => (420., 140.),
            Form::Fragment => (280., 140.),
            _ => (140., 60.),
        }
    }

    fn label_below(self) -> bool {
        matches!(
            self,
            Form::Actor | Form::Branch | Form::Dot | Form::Final | Form::Terminate | Form::Bar | Form::Exit | Form::Pin
        )
    }

    pub fn round_outline(self) -> bool {
        matches!(self, Form::Round | Form::Composite)
    }

    pub fn header(self) -> Option<f32> {
        matches!(self, Form::Lane | Form::Composite).then_some(LANE)
    }

    pub fn named(name: &str) -> Option<Form> {
        Form::ALL.iter().find(|(_, known)| *known == name).map(|(form, _)| *form)
    }

    pub fn name(self) -> &'static str {
        Form::ALL.iter().find(|(form, _)| *form == self).map_or("rect", |(_, name)| name)
    }

    pub const ALL: [(Form, &str); 26] = [
        (Form::Rect, "rect"),
        (Form::Round, "round"),
        (Form::Ellipse, "ellipse"),
        (Form::Diamond, "diamond"),
        (Form::Text, "text"),
        (Form::Cylinder, "cylinder"),
        (Form::Actor, "actor"),
        (Form::Note, "note"),
        (Form::Branch, "branch"),
        (Form::Package, "package"),
        (Form::Frame, "frame"),
        (Form::Lane, "lane"),
        (Form::Dot, "dot"),
        (Form::Final, "final"),
        (Form::Terminate, "terminate"),
        (Form::Bar, "bar"),
        (Form::Exit, "exit"),
        (Form::Composite, "composite"),
        (Form::Divider, "divider"),
        (Form::Lifeline, "lifeline"),
        (Form::Fragment, "fragment"),
        (Form::Behavior, "behavior"),
        (Form::Pin, "pin"),
        (Form::Row, "row"),
        (Form::Component, "component"),
        (Form::Node, "node"),
    ];

    pub fn holds(self) -> bool {
        matches!(self, Form::Package | Form::Frame | Form::Lane | Form::Composite | Form::Row | Form::Node)
    }

    pub fn since(self) -> u32 {
        match self {
            Form::Branch => 4,
            Form::Package | Form::Frame | Form::Lane => 5,
            Form::Dot | Form::Final | Form::Terminate | Form::Bar | Form::Exit | Form::Composite | Form::Divider => 6,
            Form::Lifeline => 7,
            Form::Fragment => 8,
            Form::Behavior | Form::Pin | Form::Row => 9,
            Form::Component | Form::Node => 10,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Head {
    None,
    Arrow,
    Triangle,
    Diamond,
    DiamondFull,
    Cross,
    Ball,
    Socket,
    TriangleFull,
    Dot,
}

impl Head {
    pub const ALL: [(Head, &str); 10] = [
        (Head::None, "none"),
        (Head::Arrow, "arrow"),
        (Head::Triangle, "triangle"),
        (Head::Diamond, "diamond"),
        (Head::DiamondFull, "fulldiamond"),
        (Head::Cross, "cross"),
        (Head::Ball, "ball"),
        (Head::Socket, "socket"),
        (Head::TriangleFull, "solidtriangle"),
        (Head::Dot, "dot"),
    ];

    pub fn since(self) -> u32 {
        match self {
            Head::Cross | Head::Ball | Head::Socket => 4,
            Head::TriangleFull | Head::Dot => 7,
            _ => 1,
        }
    }

    pub fn next(self) -> Head {
        let at = Head::ALL.iter().position(|(h, _)| *h == self).unwrap_or(0);
        Head::ALL[(at + 1) % Head::ALL.len()].0
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    pub id: u32,
    pub form: Form,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub color: u8,
    pub fill: bool,
    pub dashed: bool,
    pub parent: Option<u32>,
    pub operand: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    Shape(u32),
    Pin(u32, f32, f32),
    Point(f32, f32),
    Mid(u32),
    Life(u32),
}

impl End {
    pub fn shape(self) -> Option<u32> {
        match self {
            End::Shape(id) | End::Pin(id, ..) | End::Life(id) => Some(id),
            End::Point(..) | End::Mid(_) => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Route {
    Straight,
    Elbow,
    Curve,
}

impl Route {
    pub const ALL: [(Route, &str); 3] =
        [(Route::Straight, "straight"), (Route::Elbow, "elbow"), (Route::Curve, "curve")];

    pub fn next(self) -> Route {
        let at = Route::ALL.iter().position(|(r, _)| *r == self).unwrap_or(0);
        Route::ALL[(at + 1) % Route::ALL.len()].0
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

impl From<bool> for Anchor {
    fn from(centered: bool) -> Anchor {
        if centered { Anchor::Middle } else { Anchor::Start }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    Start,
    Middle,
    End,
}

impl Slot {
    pub fn next(self) -> Slot {
        match self {
            Slot::Start => Slot::Middle,
            Slot::Middle => Slot::End,
            Slot::End => Slot::Start,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tip {
    pub at: (f32, f32),
    pub out: (f32, f32),
    pub head: f32,
}

pub struct Trace {
    pub line: Vec<Cmd>,
    pub heads: Vec<(Vec<Cmd>, bool)>,
    pub middle: (f32, f32),
    pub upright: bool,
    pub points: Vec<(f32, f32)>,
    pub tips: [Tip; 2],
}

#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub id: u32,
    pub from: End,
    pub to: End,
    pub start: Head,
    pub end: Head,
    pub route: Route,
    pub text: String,
    pub start_text: String,
    pub end_text: String,
    pub start_along: f32,
    pub end_along: f32,
    pub color: u8,
    pub dashed: bool,
    pub holder: Option<u32>,
    pub operand: u32,
}

impl Link {
    pub(super) fn blank() -> Link {
        Link {
            id: 0,
            from: End::Point(0., 0.),
            to: End::Point(0., 0.),
            start: Head::None,
            end: Head::None,
            route: Route::Straight,
            text: String::new(),
            start_text: String::new(),
            end_text: String::new(),
            start_along: 0.,
            end_along: 0.,
            color: 0,
            dashed: false,
            holder: None,
            operand: 0,
        }
    }

    pub fn text_of(&self, slot: Slot) -> &str {
        match slot {
            Slot::Start => &self.start_text,
            Slot::Middle => &self.text,
            Slot::End => &self.end_text,
        }
    }

    pub fn text_mut(&mut self, slot: Slot) -> &mut String {
        match slot {
            Slot::Start => &mut self.start_text,
            Slot::Middle => &mut self.text,
            Slot::End => &mut self.end_text,
        }
    }

    pub fn has_end_texts(&self) -> bool {
        !self.start_text.is_empty() || !self.end_text.is_empty() || self.start_along != 0. || self.end_along != 0.
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Diagram {
    pub shapes: Vec<Shape>,
    pub links: Vec<Link>,
    pub rich: bool,
    pub numbered: bool,
    next: u32,
    kept: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Move(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub struct TextLine<'a> {
    pub x: f32,
    pub y: f32,
    pub text: &'a str,
    pub centered: bool,
    pub bold: bool,
    pub index: usize,
}

pub fn snap(v: f32) -> f32 {
    (v / GRID).round() * GRID
}

impl Diagram {
    pub fn blank() -> Diagram {
        Diagram { rich: true, ..Diagram::default() }
    }

    pub fn styled(&self, text: &str, bold: bool) -> Vec<Span> {
        if self.rich { richtext::spans(text, bold) } else { richtext::plain(text, bold) }
    }

    pub fn lines<'a>(&self, shape: &'a Shape) -> (Vec<TextLine<'a>>, Vec<f32>) {
        if shape.form == Form::Fragment {
            return self.fragment_lines(shape);
        }
        if shape.form == Form::Pin {
            return (self.pin_lines(shape), Vec::new());
        }
        shape.text_lines_for(self.rich)
    }

    pub fn shown_text(&self, link: &Link) -> String {
        if !self.numbered {
            return link.text.clone();
        }
        match self.messages().iter().position(|m| *m == link.id) {
            Some(rank) if link.text.is_empty() => format!("{}", rank + 1),
            Some(rank) => format!("{}: {}", rank + 1, link.text),
            None => link.text.clone(),
        }
    }

    pub fn label_runs(&self, text: &str) -> Vec<Span> {
        if self.rich { state::runs(text) } else { richtext::plain(text, false) }
    }

    pub fn runs(&self, shape: &Shape, plain: bool) -> Vec<Vec<Span>> {
        let (lines, _) = self.lines(shape);
        if plain || !self.rich {
            return lines.iter().map(|l| richtext::plain(l.text, l.bold)).collect();
        }
        let class =
            (shape.boxed(true) && shape.form != Form::Ellipse).then(|| uml::class_runs(&shape.text, RULE)).flatten();
        match class {
            Some(mut by_line) => lines.iter().map(|l| std::mem::take(&mut by_line[l.index])).collect(),
            None => lines.iter().map(|l| richtext::spans(l.text, l.bold)).collect(),
        }
    }

    pub(super) fn needed(&self) -> u32 {
        let links = self.links.iter().map(|l| {
            let mid = matches!(l.from, End::Mid(_)) || matches!(l.to, End::Mid(_));
            let life = matches!(l.from, End::Life(_)) || matches!(l.to, End::Life(_));
            [
                l.start.since(),
                l.end.since(),
                if mid { 4 } else { 1 },
                if life { 7 } else { 1 },
                if l.holder.is_some() { 8 } else { 1 },
                if l.has_end_texts() { 3 } else { 1 },
            ]
            .into_iter()
            .max()
            .unwrap_or(1)
        });
        let shapes = self
            .shapes
            .iter()
            .map(|s| {
                s.form.since().max(if s.operand != 0 {
                    8
                } else if s.parent.is_some() {
                    5
                } else {
                    1
                })
            })
            .max()
            .unwrap_or(1);
        links.max().unwrap_or(1).max(shapes).max(if self.rich { 2 } else { 1 }).max(if self.numbered { 7 } else { 1 })
    }

    pub fn shape(&self, id: u32) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    pub fn shape_mut(&mut self, id: u32) -> Option<&mut Shape> {
        self.shapes.iter_mut().find(|s| s.id == id)
    }

    pub fn link(&self, id: u32) -> Option<&Link> {
        self.links.iter().find(|l| l.id == id)
    }

    pub fn link_mut(&mut self, id: u32) -> Option<&mut Link> {
        self.links.iter_mut().find(|l| l.id == id)
    }

    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    pub fn add_shape(&mut self, form: Form, x: f32, y: f32, w: f32, h: f32) -> u32 {
        self.add_shape_mut(form, x, y, w, h).id
    }

    pub fn add_shape_mut(&mut self, form: Form, x: f32, y: f32, w: f32, h: f32) -> &mut Shape {
        let id = self.fresh();
        self.shapes.push(Shape {
            id,
            form,
            x,
            y,
            w,
            h,
            text: String::new(),
            color: 0,
            fill: false,
            dashed: false,
            parent: None,
            operand: 0,
        });
        self.shapes.last_mut().expect("just pushed")
    }

    pub fn add_link(&mut self, from: End, to: End, end: Head, route: Route) -> u32 {
        let id = self.fresh();
        self.links.push(Link { id, from, to, end, route, ..Link::blank() });
        id
    }

    pub fn reverse(&mut self, id: u32) -> bool {
        let Some(link) = self.link_mut(id) else { return false };
        if matches!(link.from, End::Mid(_)) || matches!(link.to, End::Mid(_)) {
            return false;
        }
        std::mem::swap(&mut link.from, &mut link.to);
        std::mem::swap(&mut link.start, &mut link.end);
        std::mem::swap(&mut link.start_text, &mut link.end_text);
        std::mem::swap(&mut link.start_along, &mut link.end_along);
        true
    }

    pub fn duplicate(&mut self, ids: &[u32], by: f32) -> Vec<u32> {
        let mut ids = ids.to_vec();
        let mut family: Vec<u32> = Vec::new();
        for id in ids.clone() {
            if self.shape(id).is_some_and(|s| s.form.holds()) {
                family.push(id);
                family.extend(self.descendants(id));
            }
        }
        for id in &family {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
        let inside = |end: End| end.shape().is_some_and(|id| family.contains(&id));
        let between: Vec<u32> = self
            .links
            .iter()
            .filter(|l| inside(l.from) && inside(l.to) && !ids.contains(&l.id))
            .map(|l| l.id)
            .collect();
        ids.extend(between);
        let before = self.shapes.clone();
        let mut twin = Vec::new();
        for shape in before.iter().filter(|s| ids.contains(&s.id)) {
            let id = self.fresh();
            twin.push((shape.id, id));
            self.shapes.push(Shape { id, x: shape.x + by, y: shape.y + by, ..shape.clone() });
        }
        for (old, new) in &twin {
            let holder = before.iter().find(|s| s.id == *old).and_then(|s| s.parent);
            let copy = holder.and_then(|p| twin.iter().find(|(o, _)| *o == p).map(|(_, n)| *n));
            if let Some(shape) = self.shape_mut(*new) {
                shape.parent = copy.or(holder);
            }
        }
        let mut copies: Vec<(u32, u32)> = Vec::new();
        let mut made: Vec<u32> = twin.iter().map(|(_, new)| *new).collect();
        let mut wanted: Vec<Link> = self.links.clone().into_iter().filter(|l| ids.contains(&l.id)).collect();
        wanted.sort_by_key(|l| matches!(l.from, End::Mid(_)) || matches!(l.to, End::Mid(_)));
        for link in wanted {
            let moved = |end: End| match end {
                End::Shape(id) => twin.iter().find(|(old, _)| *old == id).map(|(_, new)| End::Shape(*new)),
                End::Pin(id, fx, fy) => twin.iter().find(|(old, _)| *old == id).map(|(_, new)| End::Pin(*new, fx, fy)),
                End::Point(x, y) => Some(End::Point(x + by, y + by)),
                End::Mid(id) => copies.iter().find(|(old, _)| *old == id).map(|(_, new)| End::Mid(*new)),
                End::Life(id) => twin.iter().find(|(old, _)| *old == id).map(|(_, new)| End::Life(*new)),
            };
            if let (Some(from), Some(to)) = (moved(link.from), moved(link.to)) {
                let id = self.fresh();
                made.push(id);
                copies.push((link.id, id));
                self.links.push(Link { id, from, to, holder: None, operand: 0, ..link });
            }
        }
        made
    }

    pub fn remove(&mut self, ids: &[u32]) {
        let mut gone = ids.to_vec();
        for id in ids {
            gone.extend(self.descendants(*id));
        }
        self.shapes.retain(|s| !gone.contains(&s.id));
        loop {
            let held = |end: End, gone: &[u32]| match end {
                End::Mid(id) => gone.contains(&id),
                other => other.shape().is_some_and(|id| gone.contains(&id)),
            };
            let dropped: Vec<u32> = self
                .links
                .iter()
                .filter(|l| gone.contains(&l.id) || held(l.from, &gone) || held(l.to, &gone))
                .map(|l| l.id)
                .collect();
            if dropped.is_empty() {
                break;
            }
            self.links.retain(|l| !dropped.contains(&l.id));
            gone.extend(dropped);
        }
        let shapes: Vec<u32> = self.shapes.iter().map(|s| s.id).collect();
        for link in &mut self.links {
            if link.holder.is_some_and(|h| !shapes.contains(&h)) {
                (link.holder, link.operand) = (None, 0);
            }
        }
    }

    pub fn ends(&self, link: &Link) -> Option<((f32, f32), (f32, f32))> {
        let points = self.trace(link)?.points;
        Some((*points.first()?, *points.last()?))
    }

    pub fn mid(&self, id: u32) -> Option<(f32, f32)> {
        let link = self.link(id)?;
        if matches!(link.from, End::Mid(_)) || matches!(link.to, End::Mid(_)) {
            return None;
        }
        Some(self.trace(link)?.middle)
    }

    pub fn mid_at(&self, x: f32, y: f32, reach: f32, except: Option<u32>) -> Option<u32> {
        let near = |id: u32| self.mid(id).is_some_and(|m| (m.0 - x).hypot(m.1 - y) <= reach);
        self.links.iter().rev().map(|l| l.id).find(|id| Some(*id) != except && near(*id))
    }

    fn leave(&self, end: End, toward: (f32, f32), straight: bool, spread: f32) -> Option<((f32, f32), (f32, f32))> {
        let side = |dx: f32, dy: f32, w: f32, h: f32| {
            if dx.abs() * h >= dy.abs() * w { (dx.signum(), 0.) } else { (0., dy.signum()) }
        };
        Some(match end {
            End::Point(x, y) => ((x, y), side(toward.0 - x, toward.1 - y, 1., 1.)),
            End::Mid(id) => {
                let (x, y) = self.mid(id)?;
                ((x, y), side(toward.0 - x, toward.1 - y, 1., 1.))
            }
            End::Life(id) => {
                let shape = self.shape(id)?;
                (shape.border(toward), side(toward.0 - shape.center().0, toward.1 - shape.center().1, shape.w, shape.h))
            }
            End::Shape(id) => {
                let shape = self.shape(id)?;
                let (cx, cy) = shape.center();
                let out = side(toward.0 - cx, toward.1 - cy, shape.w, shape.h);
                if spread != 0. {
                    return Some((shape.border_beside(out, spread), out));
                }
                let aim = if straight { toward } else { (cx + out.0 * 1e4, cy + out.1 * 1e4) };
                (shape.border(aim), out)
            }
            End::Pin(id, fx, fy) => {
                let shape = self.shape(id)?;
                let out = if fx <= 0. {
                    (-1., 0.)
                } else if fx >= 1. {
                    (1., 0.)
                } else if fy <= 0. {
                    (0., -1.)
                } else {
                    (0., 1.)
                };
                (shape.border((shape.x + fx * shape.w, shape.y + fy * shape.h)), out)
            }
        })
    }

    fn spread(&self, link: &Link) -> f32 {
        let (End::Shape(a), End::Shape(b)) = (link.from, link.to) else { return 0. };
        let pair = |l: &Link| match (l.from, l.to) {
            (End::Shape(x), End::Shape(y)) if (x, y) == (a, b) || (x, y) == (b, a) => Some(x),
            _ => None,
        };
        let twins: Vec<u32> = self.links.iter().filter(|l| pair(l).is_some()).map(|l| l.id).collect();
        match (twins.len(), twins.iter().position(|id| *id == link.id)) {
            (n, Some(i)) if n > 1 && a != b => (i as f32 - (n - 1) as f32 / 2.) * SPREAD,
            _ => 0.,
        }
    }

    fn self_loop(&self, link: &Link) -> Option<Vec<(f32, f32)>> {
        let (End::Shape(id), End::Shape(back)) = (link.from, link.to) else { return None };
        if id != back {
            return None;
        }
        let shape = self.shape(id)?;
        let mine: Vec<u32> =
            self.links.iter().filter(|l| l.from == End::Shape(id) && l.to == End::Shape(id)).map(|l| l.id).collect();
        let k = mine.iter().position(|l| *l == link.id)? as f32;
        let reach = 26. + 14. * k;
        let start = shape.border_beside((1., 0.), -shape.h * (0.2 - 0.12 * k.min(3.)).max(-0.2));
        let end = shape.border_beside((0., -1.), shape.w * (0.2 - 0.12 * k.min(3.)));
        Some(vec![start, (start.0 + reach, start.1), (start.0 + reach, end.1 - reach), (end.0, end.1 - reach), end])
    }

    fn obstacles(&self, link: &Link) -> (Vec<route::Rect>, Vec<route::Rect>) {
        let own = [link.from.shape(), link.to.shape()];
        let boxed = |s: &Shape| (s.x, s.y, s.x + s.w, s.y + s.h);
        let others = self.shapes.iter().filter(|s| !s.form.holds() && !own.contains(&Some(s.id))).map(boxed).collect();
        let mine = self.shapes.iter().filter(|s| own.contains(&Some(s.id)) && !s.form.holds()).map(boxed).collect();
        (others, mine)
    }

    pub fn trace(&self, link: &Link) -> Option<Trace> {
        self.trace_in(link, &OnceCell::new())
    }

    pub fn traces(&self) -> (Vec<Option<Trace>>, Flow) {
        let flow = OnceCell::new();
        let list = self.links.iter().map(|l| self.trace_in(l, &flow)).collect();
        (list, flow.into_inner().unwrap_or_else(|| self.flow()))
    }

    fn trace_in(&self, link: &Link, flow: &OnceCell<Flow>) -> Option<Trace> {
        let aim = |end: End| match end {
            End::Shape(id) => self.shape(id).map(Shape::center),
            End::Pin(id, fx, fy) => self.shape(id).map(|s| (s.x + fx * s.w, s.y + fy * s.h)),
            End::Point(x, y) => Some((x, y)),
            End::Mid(id) => self.mid(id),
            End::Life(id) => self.shape(id).map(Shape::center),
        };
        let straight = link.route == Route::Straight;
        let spread = self.spread(link);
        let looped = self.self_loop(link).or_else(|| self.message_path(link, flow));
        let (a, da, b, db);
        if let Some(path) = &looped {
            let unit = |from: (f32, f32), to: (f32, f32)| {
                let len = (to.0 - from.0).hypot(to.1 - from.1).max(1e-3);
                ((to.0 - from.0) / len, (to.1 - from.1) / len)
            };
            (a, da, b, db) = (
                path[0],
                unit(path[0], path[1]),
                path[path.len() - 1],
                unit(path[path.len() - 1], path[path.len() - 2]),
            );
        } else {
            (a, da) = self.leave(link.from, aim(link.to)?, straight, spread)?;
            (b, db) = self.leave(link.to, aim(link.from)?, straight, spread)?;
        }
        let reach = ((b.0 - a.0).hypot(b.1 - a.1) * 0.4).max(30.);
        let (c1, c2) = ((a.0 + da.0 * reach, a.1 + da.1 * reach), (b.0 + db.0 * reach, b.1 + db.1 * reach));
        let route = if looped.is_some() { Route::Elbow } else { link.route };
        let mut points = match route {
            _ if looped.is_some() => looped.clone().unwrap_or_default(),
            Route::Straight => vec![a, b],
            Route::Elbow => {
                let (boxes, own) = self.obstacles(link);
                route::route(a, da, b, db, &boxes, &own)
            }
            Route::Curve => (0..=16)
                .map(|i| {
                    let (t, u) = (i as f32 / 16., 1. - i as f32 / 16.);
                    let mix = |p: f32, q: f32, r: f32, s: f32| {
                        u * u * u * p + 3. * u * u * t * q + 3. * u * t * t * r + t * t * t * s
                    };
                    (mix(a.0, c1.0, c2.0, b.0), mix(a.1, c1.1, c2.1, b.1))
                })
                .collect(),
        };
        let toward = |from: (f32, f32), to: (f32, f32)| {
            let len = (to.0 - from.0).hypot(to.1 - from.1).max(1e-3);
            ((to.0 - from.0) / len, (to.1 - from.1) / len)
        };
        let last = points.len() - 1;
        let (ua, ub) = (toward(points[1], points[0]), toward(points[last - 1], points[last]));
        let (start, end) = (head_path(link.start, a, ua), head_path(link.end, b, ub));
        let (a2, b2) = ((a.0 - ua.0 * start.2, a.1 - ua.1 * start.2), (b.0 - ub.0 * end.2, b.1 - ub.1 * end.2));
        let line = match route {
            Route::Curve => vec![Cmd::Move(a2.0, a2.1), Cmd::Curve(c1.0, c1.1, c2.0, c2.1, b2.0, b2.1)],
            _ => {
                let mut drawn = points.clone();
                (drawn[0], drawn[last]) = (a2, b2);
                drawn
                    .iter()
                    .enumerate()
                    .map(|(i, p)| if i == 0 { Cmd::Move(p.0, p.1) } else { Cmd::Line(p.0, p.1) })
                    .collect()
            }
        };
        let heads = [start, end].into_iter().filter(|(path, ..)| !path.is_empty()).map(|(path, full, _)| (path, full));
        let lengths: Vec<f32> = points.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).collect();
        let mut left = lengths.iter().sum::<f32>() / 2.;
        let (mut middle, mut upright) = (a, false);
        for (w, len) in points.windows(2).zip(&lengths) {
            if left <= *len {
                let t = left / len.max(1e-3);
                middle = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
                upright = (w[1].1 - w[0].1).abs() > (w[1].0 - w[0].0).abs();
                break;
            }
            left -= len;
        }
        let tips = [
            Tip { at: a, out: (-ua.0, -ua.1), head: head_reach(link.start) },
            Tip { at: b, out: (-ub.0, -ub.1), head: head_reach(link.end) },
        ];
        points.dedup();
        Some(Trace { line, heads: heads.collect(), middle, upright, points, tips })
    }

    pub fn label_at(trace: &Trace, i: usize, count: usize) -> (f32, f32, bool) {
        let (x, y) = trace.middle;
        match trace.upright {
            true => (x + 6., y - LINE * count as f32 / 2. + LINE * i as f32, false),
            false => (x, y - LINE * (count - i) as f32 - 2., true),
        }
    }

    pub fn tip_label_at(tip: &Tip, along: f32, i: usize, count: usize) -> (f32, f32, Anchor) {
        let gap = tip.head + 8. + along;
        let (x, y) = (tip.at.0 + tip.out.0 * gap, tip.at.1 + tip.out.1 * gap);
        let height = LINE * count as f32;
        if tip.out.0.abs() >= tip.out.1.abs() {
            let anchor = if tip.out.0 >= 0. { Anchor::Start } else { Anchor::End };
            (x, y - height - 2. + LINE * i as f32, anchor)
        } else {
            let top = if tip.out.1 >= 0. { y } else { y - height };
            (x + 8., top + LINE * i as f32, Anchor::Start)
        }
    }

    pub fn guess_width(text: &str) -> f32 {
        let em = |c: char| match c {
            'i' | 'l' | 'j' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | '`' | ' ' => 0.27,
            'I' | 't' | 'f' | 'r' | '(' | ')' | '[' | ']' | '/' | '-' => 0.38,
            'W' | 'M' | '@' => 0.95,
            'm' | 'w' | 'O' | 'Q' | 'G' | 'D' | 'H' | 'N' | 'U' | 'C' | 'R' | 'A' | 'B' | 'K' | 'V' | 'X' | 'Y'
            | 'Z' => 0.72,
            c if c.is_ascii_uppercase() => 0.64,
            c if c.is_ascii_digit() => 0.6,
            c if c.is_ascii() => 0.56,
            c if c as u32 >= 0x1F000 => 1.2,
            c if c as u32 >= 0x2E80 => 1.,
            _ => 0.58,
        };
        text.split('\n').map(|line| line.chars().map(|c| em(c) * FONT).sum::<f32>()).fold(0., f32::max)
    }

    pub fn tip_label_box(&self, link: &Link, slot: Slot, trace: &Trace) -> Option<(f32, f32, f32, f32)> {
        let (text, along, tip) = match slot {
            Slot::Start => (&link.start_text, link.start_along, trace.tips[0]),
            Slot::End => (&link.end_text, link.end_along, trace.tips[1]),
            Slot::Middle => return None,
        };
        if text.is_empty() {
            return None;
        }
        let count = text.split('\n').count();
        let (x, y, anchor) = Diagram::tip_label_at(&tip, along, 0, count);
        let w = Diagram::guess_width(text);
        let left = match anchor {
            Anchor::Start => x,
            Anchor::Middle => x - w / 2.,
            Anchor::End => x - w,
        };
        Some((left, y, left + w, y + LINE * count as f32))
    }

    pub fn tip_label_hit(&self, x: f32, y: f32) -> Option<(u32, Slot)> {
        let flow = OnceCell::new();
        self.links.iter().rev().find_map(|link| {
            let trace = self.trace_in(link, &flow)?;
            [Slot::Start, Slot::End].into_iter().find_map(|slot| {
                let (x0, y0, x1, y1) = self.tip_label_box(link, slot, &trace)?;
                ((x0 - 4.)..=(x1 + 4.)).contains(&x).then_some(())?;
                ((y0 - 2.)..=(y1 + 2.)).contains(&y).then_some((link.id, slot))
            })
        })
    }

    pub fn along_to(&self, link: &Link, slot: Slot, x: f32, y: f32) -> f32 {
        let Some(trace) = self.trace(link) else { return 0. };
        let tip = if slot == Slot::Start { trace.tips[0] } else { trace.tips[1] };
        let stroke: f32 = trace.points.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
        let dragged = (x - tip.at.0) * tip.out.0 + (y - tip.at.1) * tip.out.1;
        (dragged - tip.head - 8.).clamp(0., (stroke - tip.head - 16.).max(0.))
    }

    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        self.bounds_of(&self.traces().0)
    }

    pub fn bounds_of(&self, traces: &[Option<Trace>]) -> Option<(f32, f32, f32, f32)> {
        let boxes = self.shapes.iter().map(|s| {
            if s.form == Form::Pin {
                let room = s.text.split('\n').map(Diagram::guess_width).fold(0., f32::max) + 4.;
                let tall = LINE * s.text.split('\n').count() as f32 + 4.;
                return (s.x - room, s.y - tall, s.x + s.w + room, s.y + s.h + tall);
            }
            let below = if s.form.label_below() { 4. + LINE * s.text.split('\n').count() as f32 } else { 0. };
            (s.x, s.y, s.x + s.w, s.y + s.h + below)
        });
        let drawn = || self.links.iter().zip(traces).filter_map(|(l, t)| Some((l, t.as_ref()?)));
        let ends = drawn().flat_map(|(_, t)| t.points.iter().copied());
        let texts = drawn().flat_map(|(l, t)| {
            [Slot::Start, Slot::End]
                .map(|slot| self.tip_label_box(l, slot, t))
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
        });
        let middles =
            drawn().map(|(l, t)| (self.shown_text(l), t)).filter(|(text, _)| !text.is_empty()).map(|(text, t)| {
                let count = text.split('\n').count();
                let (x, y, centered) = Diagram::label_at(t, 0, count);
                let w = Diagram::guess_width(&text);
                let left = if centered { x - w / 2. } else { x };
                (left, y - LINE, left + w, y + LINE * count as f32)
            });
        boxes
            .chain(texts)
            .chain(middles)
            .chain(ends.map(|(x, y)| (x, y, x, y)))
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }
}

#[cfg(test)]
mod tests;
