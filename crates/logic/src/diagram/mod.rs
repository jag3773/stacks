//! Diagrams: shapes, arrows between them, and their file. The file
//! is a plain SVG, readable anywhere, that also carries its source: that is what
//! the app rereads to continue the drawing. Pure functions, no UI dependency.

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

/// Stroke colors, as `0xrrggbb`: mid tones, readable on a light background
/// as on a dark one. The first is the neutral; in the app, the
/// theme replaces it with its text color.
pub const COLORS: [u32; 6] = [0x7d8590, 0xe5534b, 0xd98e2b, 0x3fa45b, 0x4a8fe0, 0xa371f7];
/// Step of the grid shapes snap to.
pub const GRID: f32 = 10.;
/// Text size and line height.
pub const FONT: f32 = 14.;
pub const LINE: f32 = 18.;
/// Distance between arrows that run side by side between the same two shapes.
const SPREAD: f32 = 18.;
/// Height of the header of a swimlane. `Form::header` returns it for the forms that have one; the two
/// outlines (`Lane`, `Composite`) draw their rule at this constant directly rather than through
/// `header()`, because they are already inside the match arm of the form that has it.
pub const LANE: f32 = 26.;
/// Width of the header of a horizontal swimlane, where its name is written.
pub const ROW: f32 = 100.;
/// Side of a pin, and how far from a border a pin is let go to sit on it.
pub const PIN: f32 = 14.;
/// How far the top and the right face of a node (a 3D box) stand out of its front face.
pub const DEPTH: f32 = 12.;
/// Text line that separates two compartments of a box (UML class, table).
pub const RULE: &str = "---";
/// Highest version of the file's source that this build reads. A file of a higher version
/// is never opened for editing: saving it would drop what this build does not know. A file is
/// written with the lowest version that can say what it holds (`Diagram::needed`), so a diagram
/// that uses nothing new still opens in the builds before.
///
/// 1: shapes and arrows. 2: `rich`, styled text. 3: `ends`, the texts at the ends of an arrow.
/// 4: the heads `cross`, `ball`, `socket`, and an arrow held by another's middle (`m<id>`).
/// 5: the forms `package`, `frame`, `lane` and the `in` lines: what a shape holds.
/// 6: the forms of state machines: `dot`, `final`, `terminate`, `bar`, `exit`, `composite`, `divider`.
/// 7: sequence diagrams: the form `lifeline`, the heads `solidtriangle` and `dot`, the ends `l<id>`.
/// 8: combined fragments: the form `fragment`, the `held` lines of the messages in them.
/// 9: activity diagrams: the forms `behavior`, `pin` (held by the shape whose border it sits on) and `row`.
/// 10: components and deployment: the forms `component` and `node`.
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
    /// A small diamond, its text under it: an association of three or more ends, a decision.
    Branch,
    /// A package: a folder, its name in the tab. Holds shapes.
    Package,
    /// A frame, its title at the top left: a system boundary, a composite state. Holds shapes.
    Frame,
    /// A swimlane: a column under a header with its name. Holds shapes.
    Lane,
    /// A filled dot, text under it: an initial state, a junction.
    Dot,
    /// A circle with a dot in it: a final state.
    Final,
    /// A cross: the end of a state machine's life.
    Terminate,
    /// A thick bar: a fork or a join.
    Bar,
    /// A circle with a cross in it: an exit point.
    Exit,
    /// A composite state: a rounded frame, its name in a header. Holds shapes.
    Composite,
    /// A dashed line across a composite state: the border of its regions.
    Divider,
    /// A lifeline of a sequence diagram: a head with a name, and a dashed line down that the
    /// messages make as long as they need (`Diagram::fit_sequence`).
    Lifeline,
    /// A combined fragment of a sequence diagram: an operator in a tab (`alt`, `loop`…), operands under
    /// guards cut by dashed lines. The messages it holds give it its height (`Diagram::fit_sequence`).
    Fragment,
    /// A call behaviour action of an activity diagram: a rounded rectangle with a rake in a corner.
    Behavior,
    /// A pin or a port: a small square that sits on the border of the shape that holds it (`Diagram::seat`).
    Pin,
    /// A horizontal swimlane: a row with its name in a header on the left. Holds shapes.
    Row,
    /// A component: a rectangle with its small icon in the top right corner.
    Component,
    /// A node of a deployment diagram: a 3D box, its name in the front face. Holds shapes.
    Node,
}

impl Form {
    /// Size of a new shape of this form: the one source for the canvas, the library, Mermaid and MCP.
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

    /// Whether the text is written under the shape rather than in it.
    fn label_below(self) -> bool {
        matches!(
            self,
            Form::Actor | Form::Branch | Form::Dot | Form::Final | Form::Terminate | Form::Bar | Form::Exit | Form::Pin
        )
    }

    /// Whether the outline has a corner radius to set (the inspector offers it).
    pub fn round_outline(self) -> bool {
        matches!(self, Form::Round | Form::Composite)
    }

    /// Height of the header where the name is written, for the forms that have one on top.
    pub fn header(self) -> Option<f32> {
        matches!(self, Form::Lane | Form::Composite).then_some(LANE)
    }

    /// The form a name in a file or an MCP call stands for.
    pub fn named(name: &str) -> Option<Form> {
        Form::ALL.iter().find(|(_, known)| *known == name).map(|(form, _)| *form)
    }

    /// The name of this form in a file and in MCP.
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

    /// Whether shapes dropped on it belong to it.
    pub fn holds(self) -> bool {
        matches!(self, Form::Package | Form::Frame | Form::Lane | Form::Composite | Form::Row | Form::Node)
    }

    /// The version of the file that first had this form.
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

/// Arrowhead. With solid or dashed stroke, they cover UML:
/// association, inheritance (triangle), aggregation and composition (diamonds).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Head {
    None,
    Arrow,
    Triangle,
    Diamond,
    DiamondFull,
    /// A small cross on the stroke: an association end that cannot be navigated.
    Cross,
    /// A ball (`-o`): a provided interface.
    Ball,
    /// A socket (`-(`): a required interface.
    Socket,
    /// A filled triangle: a synchronous call.
    TriangleFull,
    /// A filled dot: the end of a message that is found or lost.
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

    /// The version of the file that first had this head.
    pub fn since(self) -> u32 {
        match self {
            Head::Cross | Head::Ball | Head::Socket => 4,
            Head::TriangleFull | Head::Dot => 7,
            _ => 1,
        }
    }

    /// The next head, to switch with one click.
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
    /// Index in `COLORS`.
    pub color: u8,
    /// Background tinted with the stroke color.
    pub fill: bool,
    pub dashed: bool,
    /// The shape that holds this one: it moves, is copied and removed with it. It comes first in
    /// `Diagram::shapes`, so it is drawn under.
    pub parent: Option<u32>,
    /// Which operand of its holder (a combined fragment) it is in: a fragment inside an `alt`'s second branch.
    pub operand: u32,
}

/// End of an arrow: attached to a shape, which it follows, or set at a place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    /// Attached to the shape, on the side facing the other end.
    Shape(u32),
    /// Attached to a precise point of the shape: its place in the rectangle that
    /// contains it, from 0 to 1 in width and height.
    Pin(u32, f32, f32),
    Point(f32, f32),
    /// The middle of another arrow, which it follows: the dotted line of an association class.
    Mid(u32),
    /// A lifeline of a sequence diagram: the arrow is a message, at the height its order gives it.
    Life(u32),
}

impl End {
    /// The shape this end is attached to.
    pub fn shape(self) -> Option<u32> {
        match self {
            End::Shape(id) | End::Pin(id, ..) | End::Life(id) => Some(id),
            End::Point(..) | End::Mid(_) => None,
        }
    }
}

/// Route of an arrow between its two ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Route {
    Straight,
    /// Right-angled: it leaves the shape by a side, then turns.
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

/// Which side of its text a line of text is attached by.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

impl From<bool> for Anchor {
    /// `centered`, as a placed line of text says it.
    fn from(centered: bool) -> Anchor {
        if centered { Anchor::Middle } else { Anchor::Start }
    }
}

/// The three texts of an arrow: at its start, in its middle, at its end.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    Start,
    Middle,
    End,
}

impl Slot {
    /// The next one, to go through them with one key.
    pub fn next(self) -> Slot {
        match self {
            Slot::Start => Slot::Middle,
            Slot::Middle => Slot::End,
            Slot::End => Slot::Start,
        }
    }
}

/// One end of an arrow: where its stroke meets what it links, and which way it goes from there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tip {
    pub at: (f32, f32),
    /// Unit direction of the stroke, going away from the end.
    pub out: (f32, f32),
    /// How far the head reaches along the stroke.
    pub head: f32,
}

/// An arrow ready to draw.
pub struct Trace {
    /// The stroke, shortened where a closed head ends it.
    pub line: Vec<Cmd>,
    /// The heads: their path, and whether it is filled.
    pub heads: Vec<(Vec<Cmd>, bool)>,
    /// Middle of the stroke, where its text is written.
    pub middle: (f32, f32),
    /// The stroke is vertical at its middle: its text goes beside it, not on it.
    pub upright: bool,
    /// Points the stroke passes through, from one end to the other.
    pub points: Vec<(f32, f32)>,
    /// Its two ends: start, then end.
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
    /// The text in the middle of the stroke.
    pub text: String,
    /// The texts at its ends (a role, a multiplicity), and how far from the end each was dragged.
    pub start_text: String,
    pub end_text: String,
    pub start_along: f32,
    pub end_along: f32,
    pub color: u8,
    pub dashed: bool,
    /// The combined fragment a message is in, and which of its operands.
    pub holder: Option<u32>,
    pub operand: u32,
}

impl Link {
    /// An arrow with nothing set, for the file's reader to fill.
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

    /// Whether the arrow has anything at its ends: it then needs a file of version 3.
    pub fn has_end_texts(&self) -> bool {
        !self.start_text.is_empty() || !self.end_text.is_empty() || self.start_along != 0. || self.end_along != 0.
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Diagram {
    /// In drawing order: the last shape is on top.
    pub shapes: Vec<Shape>,
    pub links: Vec<Link>,
    /// Texts are read for the marks of notes (`*italic*`, `<u>underline</u>`…). Off for a diagram
    /// made before they existed, whose texts keep their stars as they are.
    pub rich: bool,
    /// The messages of a sequence diagram show their number: `3: call()`.
    pub numbered: bool,
    next: u32,
    /// Source lines this build cannot read, kept as they were and written back after the elements.
    kept: Vec<String>,
}

/// Path segment, as in the `d` attribute of a `<path>`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Move(f32, f32),
    Line(f32, f32),
    /// Cubic Bézier curve: two control points, then the end point.
    Curve(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A placed line of text: top-left corner or top middle, depending on `centered`.
#[derive(Clone, PartialEq, Debug)]
pub struct TextLine<'a> {
    pub x: f32,
    pub y: f32,
    pub text: &'a str,
    pub centered: bool,
    pub bold: bool,
    /// Index of the line in the shape's text (the rules between compartments count).
    pub index: usize,
}

pub fn snap(v: f32) -> f32 {
    (v / GRID).round() * GRID
}

impl Diagram {
    /// An empty diagram of today: its texts are styled.
    pub fn blank() -> Diagram {
        Diagram { rich: true, ..Diagram::default() }
    }

    /// The runs of one line of text, in the styles its marks ask for, if this diagram reads them.
    pub fn styled(&self, text: &str, bold: bool) -> Vec<Span> {
        if self.rich { richtext::spans(text, bold) } else { richtext::plain(text, bold) }
    }

    /// Where each line of the text of `shape` is written, and its separators, as this diagram reads its texts.
    pub fn lines<'a>(&self, shape: &'a Shape) -> (Vec<TextLine<'a>>, Vec<f32>) {
        // A combined fragment is laid out with its messages.
        if shape.form == Form::Fragment {
            return self.fragment_lines(shape);
        }
        if shape.form == Form::Pin {
            return (self.pin_lines(shape), Vec::new());
        }
        shape.text_lines_for(self.rich)
    }

    /// The text in the middle of an arrow, as it is shown: a message of a numbered diagram begins with its number.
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

    /// The runs of a line of the text in the middle of an arrow: a transition's `[guard]` is in italics.
    pub fn label_runs(&self, text: &str) -> Vec<Span> {
        if self.rich { state::runs(text) } else { richtext::plain(text, false) }
    }

    /// The runs of each line `shape.text_lines()` places, in the same order: styled as the diagram
    /// reads its texts, a class box by the notation of UML, or as typed (`plain`: while it is written).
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

    /// The lowest version of the source that can say all this diagram holds.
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

    /// As `add_shape`, for a caller that sets the new shape up at once.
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

    /// Turns an arrow around: its ends, its heads and the texts at its ends change places. `false` if it holds
    /// on to the middle of another arrow (an association class), which has a way round only.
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

    /// Copy of elements `ids`, offset; returns the ids of the copies.
    /// An arrow is only copied along with the shapes it links.
    pub fn duplicate(&mut self, ids: &[u32], by: f32) -> Vec<u32> {
        // What a container holds comes with it, and so do the arrows between those shapes.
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
        // A copy is held by the copy of its holder, or else by the holder of the original.
        for (old, new) in &twin {
            let holder = before.iter().find(|s| s.id == *old).and_then(|s| s.parent);
            let copy = holder.and_then(|p| twin.iter().find(|(o, _)| *o == p).map(|(_, n)| *n));
            if let Some(shape) = self.shape_mut(*new) {
                shape.parent = copy.or(holder);
            }
        }
        let mut copies: Vec<(u32, u32)> = Vec::new();
        let mut made: Vec<u32> = twin.iter().map(|(_, new)| *new).collect();
        // An arrow that holds on to another's middle is copied after it, to find its copy.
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
                // A copy of a message is not in the fragment of the original: it comes last, after them.
                self.links.push(Link { id, from, to, holder: None, operand: 0, ..link });
            }
        }
        made
    }

    /// Removes elements `ids`, the shapes they hold, the arrows attached to removed shapes, and those attached to removed arrows.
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
        // The messages of a fragment that is gone are no longer in it.
        let shapes: Vec<u32> = self.shapes.iter().map(|s| s.id).collect();
        for link in &mut self.links {
            if link.holder.is_some_and(|h| !shapes.contains(&h)) {
                (link.holder, link.operand) = (None, 0);
            }
        }
    }

    /// The two ends of the stroke, where it touches what it links. `None` if an
    /// attached shape is gone.
    pub fn ends(&self, link: &Link) -> Option<((f32, f32), (f32, f32))> {
        let points = self.trace(link)?.points;
        Some((*points.first()?, *points.last()?))
    }

    /// The middle of arrow `id`, where an association class holds on. Not of an arrow that itself
    /// holds on to another's middle: the middle of a middle would never end.
    pub fn mid(&self, id: u32) -> Option<(f32, f32)> {
        let link = self.link(id)?;
        if matches!(link.from, End::Mid(_)) || matches!(link.to, End::Mid(_)) {
            return None;
        }
        Some(self.trace(link)?.middle)
    }

    /// The arrow whose middle is within `reach` of this point, other than `except`.
    pub fn mid_at(&self, x: f32, y: f32, reach: f32, except: Option<u32>) -> Option<u32> {
        let near = |id: u32| self.mid(id).is_some_and(|m| (m.0 - x).hypot(m.1 - y) <= reach);
        self.links.iter().rev().map(|l| l.id).find(|id| Some(*id) != except && near(*id))
    }

    /// Where an end leaves what it holds, and in which direction: toward
    /// `toward` for a straight stroke, otherwise through the side facing it.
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
            // Messages have their own way (`message_path`); this is for an arrow that is not one.
            End::Life(id) => {
                let shape = self.shape(id)?;
                (shape.border(toward), side(toward.0 - shape.center().0, toward.1 - shape.center().1, shape.w, shape.h))
            }
            End::Shape(id) => {
                let shape = self.shape(id)?;
                let (cx, cy) = shape.center();
                let out = side(toward.0 - cx, toward.1 - cy, shape.w, shape.h);
                // One of several arrows between the same two shapes: it leaves beside the others.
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

    /// How far to one side an arrow leaves its shapes, when it is one of several between the same two
    /// (joined shape to shape, not by a pin): the first goes to one side of the middle, the last to the
    /// other, by order of making, so that they run side by side instead of stacked.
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

    /// The way of an arrow from a shape to itself (a transition that stays in its state): a loop out of
    /// its right side and back into its top, wider for each further one on the same shape.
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
        // Down the right side, a little lower for each; in at the top, a little further left.
        let start = shape.border_beside((1., 0.), -shape.h * (0.2 - 0.12 * k.min(3.)).max(-0.2));
        let end = shape.border_beside((0., -1.), shape.w * (0.2 - 0.12 * k.min(3.)));
        Some(vec![start, (start.0 + reach, start.1), (start.0 + reach, end.1 - reach), (end.0, end.1 - reach), end])
    }

    /// The boxes a right-angled arrow goes around: those of the shapes that hold nothing (a frame is
    /// crossed, what is in it is not), and apart, the boxes of the two shapes it links.
    fn obstacles(&self, link: &Link) -> (Vec<route::Rect>, Vec<route::Rect>) {
        let own = [link.from.shape(), link.to.shape()];
        let boxed = |s: &Shape| (s.x, s.y, s.x + s.w, s.y + s.h);
        let others = self.shapes.iter().filter(|s| !s.form.holds() && !own.contains(&Some(s.id))).map(boxed).collect();
        let mine = self.shapes.iter().filter(|s| own.contains(&Some(s.id)) && !s.form.holds()).map(boxed).collect();
        (others, mine)
    }

    /// Drawing of an arrow: its stroke along its route, its heads, its middle.
    pub fn trace(&self, link: &Link) -> Option<Trace> {
        self.trace_in(link, &OnceCell::new())
    }

    /// The drawing of every arrow, and what the messages add, worked out together: one pass over
    /// the diagram instead of one for each message.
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
        // A loop, a message: the way is given, the ends are where it begins and ends.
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
        // A loop is right-angled, whatever the route asked for.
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
        // The stroke stops at the base of a closed head.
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
        // The middle is found along the stroke, not between its two ends.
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

    /// Where line `i` of the `count` lines of an arrow's text is written: above
    /// a lying stroke, centered; right of a standing stroke. Also returns whether
    /// it is centered.
    pub fn label_at(trace: &Trace, i: usize, count: usize) -> (f32, f32, bool) {
        let (x, y) = trace.middle;
        match trace.upright {
            true => (x + 6., y - LINE * count as f32 / 2. + LINE * i as f32, false),
            false => (x, y - LINE * (count - i) as f32 - 2., true),
        }
    }

    /// Where line `i` of the `count` lines of the text at an end of an arrow is written, `along`
    /// further down its stroke: beyond the head, above a lying stroke, right of a standing one,
    /// so that it covers neither the shape, nor the head, nor the stroke.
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

    /// Width a text takes, as a guess for the places that cannot measure it (the size of a tab, of
    /// the file's drawing, finding a text under the pointer): the longest line, each letter by its
    /// usual share of an em in the app's font, CJK and emoji wide.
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

    /// Rectangle (left, top, right, bottom) of the text at an end of an arrow.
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

    /// The arrow end text under this point.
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

    /// How far down the stroke from its end a text dragged to this point goes.
    pub fn along_to(&self, link: &Link, slot: Slot, x: f32, y: f32) -> f32 {
        let Some(trace) = self.trace(link) else { return 0. };
        let tip = if slot == Slot::Start { trace.tips[0] } else { trace.tips[1] };
        let stroke: f32 = trace.points.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
        let dragged = (x - tip.at.0) * tip.out.0 + (y - tip.at.1) * tip.out.1;
        (dragged - tip.head - 8.).clamp(0., (stroke - tip.head - 16.).max(0.))
    }

    /// Rectangle containing the whole diagram: (left, top, right, bottom).
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        self.bounds_of(&self.traces().0)
    }

    /// The same, from the drawing of the arrows when it is at hand.
    pub fn bounds_of(&self, traces: &[Option<Trace>]) -> Option<(f32, f32, f32, f32)> {
        let boxes = self.shapes.iter().map(|s| {
            if s.form == Form::Pin {
                // Its name is outside the border, on whichever side that is.
                let room = s.text.split('\n').map(Diagram::guess_width).fold(0., f32::max) + 4.;
                let tall = LINE * s.text.split('\n').count() as f32 + 4.;
                return (s.x - room, s.y - tall, s.x + s.w + room, s.y + s.h + tall);
            }
            // A stick figure's text is written under it.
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
        // The text in the middle too: right of a standing stroke or of a message to itself, it goes past the stroke.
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
