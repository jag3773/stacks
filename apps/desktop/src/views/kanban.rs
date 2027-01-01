pub use logic::kanban::*;

gpui::actions!(
    kanban,
    [CardUp, CardDown, CardLeft, CardRight, CarryUp, CarryDown, CarryLeft, CarryRight, CardEdit, CardRemove]
);

use gpui::{App, Context, Div, Entity, FocusHandle, Pixels, Window, div, prelude::*, px, svg};

use crate::{ui::theme::Theme, views::field::Field};

pub struct Board {
    text: bool,
    was: bool,
    drag: Option<((usize, usize), (usize, usize))>,
    card: std::rc::Rc<std::cell::Cell<Pixels>>,
    scroll: gpui::ScrollHandle,
    field: Option<(Slot, Entity<Field>)>,
    focus: FocusHandle,
    at: Option<(usize, usize)>,
}

impl Board {
    pub fn new(cx: &mut App) -> Self {
        Board {
            text: false,
            was: false,
            drag: None,
            card: Default::default(),
            scroll: Default::default(),
            field: None,
            focus: cx.focus_handle(),
            at: None,
        }
    }

    pub fn shows_text(&self) -> bool {
        self.text
    }

    pub fn toggle_text(&mut self) -> bool {
        self.text = !self.text;
        self.text
    }

    pub fn reloaded(&mut self, same: bool, is_board: bool) {
        self.text &= same;
        self.was = is_board;
    }

    pub fn typed(&mut self, is_board: bool) {
        self.text |= is_board && !self.was;
        self.was = is_board;
    }

    pub fn field(&self) -> &Option<(Slot, Entity<Field>)> {
        &self.field
    }

    pub fn open_field(&mut self, slot: Slot, field: Entity<Field>) {
        self.field = Some((slot, field));
    }

    pub fn close_field(&mut self) {
        self.field = None;
    }

    pub fn take_field(&mut self) -> Option<(Slot, Entity<Field>)> {
        self.field.take()
    }

    pub fn drag(&self) -> Option<((usize, usize), (usize, usize))> {
        self.drag
    }

    pub fn set_drag(&mut self, drag: Option<((usize, usize), (usize, usize))>) {
        self.drag = drag;
    }

    pub fn take_drag(&mut self) -> Option<((usize, usize), (usize, usize))> {
        self.drag.take()
    }

    pub fn at(&self) -> Option<(usize, usize)> {
        self.at
    }

    pub fn set_at(&mut self, at: Option<(usize, usize)>) {
        self.at = at;
    }

    pub fn card(&self) -> &std::rc::Rc<std::cell::Cell<Pixels>> {
        &self.card
    }

    pub fn scroll(&self) -> &gpui::ScrollHandle {
        &self.scroll
    }

    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    New(usize),
    Card(usize, usize),
    Column(usize),
    NewColumn,
}

impl Slot {
    pub fn text(self, note: &str) -> Option<String> {
        let all = columns(note);
        match self {
            Slot::Card(c, i) => all.get(c)?.cards.get(i).map(|card| card.text.to_string()),
            Slot::Column(c) => all.get(c).map(|column| column.title.to_string()),
            Slot::New(_) | Slot::NewColumn => Some(String::new()),
        }
    }

    pub fn follow(self, old: &str, new: &str) -> Option<Slot> {
        let lines = |note: &str| -> Vec<(Slot, usize)> {
            let column = |(c, column): (usize, &Column)| match self {
                Slot::Card(..) => {
                    column.cards.iter().enumerate().map(|(i, card)| (Slot::Card(c, i), card.line.start)).collect()
                }
                _ => vec![(Slot::Column(c), column.line.start)],
            };
            columns(note).iter().enumerate().flat_map(column).collect()
        };
        let from = match self {
            Slot::NewColumn => return Some(self),
            Slot::New(c) => {
                let kept = columns(old).len() == columns(new).len();
                return match Slot::Column(c).follow(old, new) {
                    Some(Slot::Column(c)) => Some(Slot::New(c)),
                    _ => kept.then_some(self),
                };
            }
            from => from,
        };
        let said = from.text(old)?;
        let same = |note: &str| -> Vec<(Slot, usize)> {
            lines(note).into_iter().filter(|(slot, _)| slot.text(note).as_ref() == Some(&said)).collect()
        };
        let (was, now) = (same(old), same(new));
        if was.len() > 1 && now.len() < was.len() {
            return None;
        }
        let start = was.iter().find(|(slot, _)| *slot == from)?.1;
        let there = logic::merge::follow(old, new, start + 1).checked_sub(1);
        let moved = || now.first().filter(|_| was.len() == 1 && now.len() == 1);
        now.iter().find(|(_, at)| Some(*at) == there).or_else(moved).map(|(slot, _)| *slot)
    }

    pub fn instead(self, old: &str, new: &str) -> Slot {
        match self {
            Slot::Card(c, _) | Slot::New(c) if !columns(new).is_empty() => {
                Slot::New(c).follow(old, new).unwrap_or(Slot::New(0))
            }
            _ => Slot::NewColumn,
        }
    }
}

pub const COLUMN: f32 = 250.;
pub const NARROW: f32 = 140.;

pub fn card_box(t: Theme) -> Div {
    div()
        .px(t.px(12.))
        .py(t.px(10.))
        .rounded(t.large())
        .bg(t.bg)
        .border_1()
        .border_color(gpui::transparent_black())
        .flex()
        .items_start()
        .gap(t.px(9.))
}

pub fn check_box(done: bool, t: Theme) -> Div {
    let mut ring = div().size(t.px(14.)).flex_none().mt(t.px(3.)).rounded_full().border_color(if done {
        t.accent
    } else {
        t.soft
    });
    let widths = &mut ring.style().border_widths;
    (widths.top, widths.right, widths.bottom, widths.left) =
        (Some(px(1.5).into()), Some(px(1.5).into()), Some(px(1.5).into()), Some(px(1.5).into()));
    ring.when(done, |d| {
        d.bg(t.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(svg().path("check.svg").size(t.px(10.)).text_color(t.bg))
    })
}

pub fn card_text(text: &str, done: bool, t: Theme) -> Div {
    div().flex_1().min_w_0().when(done, |d| d.text_color(t.dim).line_through()).child(text.to_string())
}

#[derive(Clone)]
pub struct Dragged {
    pub pane: usize,
    pub from: (usize, usize),
    pub text: String,
    pub done: bool,
    pub width: Pixels,
    pub theme: Theme,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        card_box(t)
            .w(self.width)
            .border_color(t.accent)
            .shadow(t.floating())
            .text_size(t.font_body())
            .text_color(t.text)
            .child(check_box(self.done, t))
            .child(card_text(&self.text, self.done, t))
    }
}
