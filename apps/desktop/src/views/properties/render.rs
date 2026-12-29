//! The card drawn: the path, the rows, the field of the cell being typed in and the names offered under it.

use super::*;
use gpui::{Div, FontWeight, MouseButton, Stateful, canvas, div, px, svg};

use crate::ui::{
    keys,
    widgets::{button, popover, tip},
};

/// Height of a row and width of the names, at scale 1.
const ROW: f32 = 26.;
const NAMES: f32 = 116.;

impl Render for PropertyCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        self.seen.set(None);
        let frame = div()
            .id("properties")
            .debug_selector(|| "properties".into())
            .track_focus(&self.focus)
            .w_full()
            .rounded(t.band())
            .border_1()
            .border_color(t.border)
            .bg(t.bg)
            .font_family(t.mono)
            .text_size(t.px(12.5))
            .text_color(t.text)
            // The note under it neither takes the click nor shows its own handles; the wheel still scrolls it.
            .block_mouse_except_scroll()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .cursor_default();
        if let Some(problem) = &self.problem {
            return frame.child(self.render_problem(problem.clone()));
        }
        let held = self.focus.is_focused(window);
        let rows = self.rows.clone();
        let rows = rows.iter().enumerate().map(|(i, row)| self.render_row(i, row, held, cx));
        let rows: Vec<_> = rows.collect();
        let draft = self.draft.clone().map(|name| self.render_draft(name, cx));
        Self::listen(frame, cx)
            .child(self.render_head(cx))
            .child(div().py(t.px(8.)).flex().flex_col().children(rows).children(draft))
    }
}

impl PropertyCard {
    fn render_problem(&self, problem: SharedString) -> Div {
        let t = self.theme;
        div()
            .debug_selector(|| "properties-problem".into())
            .px(t.px(14.))
            .py(t.px(9.))
            .flex()
            .gap(t.px(8.))
            .font_family(t.sans)
            .text_size(t.font_small())
            .child(svg().path("alert.svg").size(t.px(16.)).flex_none().text_color(t.signal))
            .child(div().flex_1().min_w_0().child(problem))
    }

    /// The path of the note, and the two buttons that act on the whole card.
    fn render_head(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        div()
            .h(t.px(36.))
            .pl(t.px(14.))
            .pr(t.px(4.))
            .flex()
            .items_center()
            .gap(t.px(2.))
            .border_b_1()
            .border_color(t.border)
            .text_color(t.soft)
            .child(
                div()
                    .debug_selector(|| "properties-path".into())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.path.clone()),
            )
            .child(
                button("property-add", "plus.svg", false, t)
                    .debug_selector(|| "property-add".into())
                    .tooltip(tip(add_label(), keys::of(cx, &crate::actions::AddProperty), t))
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            )
            .child(
                button("property-yaml", "code.svg", false, t)
                    .debug_selector(|| "property-yaml".into())
                    .tooltip(tip(
                        tr("Show the properties as YAML", "Afficher les propriétés en YAML"),
                        keys::of(cx, &crate::actions::ToggleProperties),
                        t,
                    ))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CardEvent::Source(None)))),
            )
    }

    /// A cell: where it is told when it has the keys, so that the note can scroll to it.
    fn cell(&self, row: usize, part: Part, on: bool) -> Stateful<Div> {
        let (t, seen) = (self.theme, self.seen.clone());
        let name = part == Part::Name;
        div()
            .id((if name { "property-name" } else { "property-value" }, row))
            .debug_selector(move || format!("property-{}-{row}", if name { "name" } else { "value" }))
            .relative()
            .min_h(t.px(ROW))
            .px(t.px(6.))
            .flex()
            .items_center()
            .rounded(t.small())
            .when(name, |d| d.w(t.px(NAMES)).flex_none().text_color(t.soft))
            .when(!name, |d| d.flex_1().min_w_0())
            .when(on, |d| {
                let typing = self.typed_here(row, part).is_some();
                d.map(|d| if typing { d.border_1().border_color(t.accent) } else { d.bg(t.selection) })
                    .child(canvas(|_, _, _| (), move |bounds, _, _, _| seen.set(Some(bounds))).absolute().inset_0())
            })
    }

    fn typed_here(&self, row: usize, part: Part) -> Option<&Typing> {
        self.typing.as_ref().filter(|typing| (typing.row, typing.part) == (row, part))
    }

    fn render_row(&self, i: usize, row: &Property, held: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let typed = |part| self.typed_here(i, part).map(|typing| typing.field.clone());
        let (naming, valuing) = (typed(Part::Name), typed(Part::Value));
        let on = |part| (held && self.at == (i, part)) || self.typed_here(i, part).is_some();
        let edit = |part| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                if this.typed_here(i, part).is_none() {
                    this.commit(cx);
                    this.at = (i, part);
                    this.edit(window, cx);
                }
            })
        };
        let row_on = held && self.at.0 == i;
        div()
            .id(("property", i))
            .group("property-row")
            .w_full()
            .px(t.px(8.))
            .flex()
            .items_start()
            .child(self.cell(i, Part::Name, on(Part::Name)).cursor_text().on_click(edit(Part::Name)).map(|d| {
                match naming {
                    Some(field) => d.text_color(t.text).child(field),
                    None => d.child(div().min_w_0().truncate().child(row.name.clone())),
                }
            }))
            .child(self.cell(i, Part::Value, on(Part::Value)).on_click(edit(Part::Value)).map(|d| match valuing {
                Some(field) => d.child(field),
                None => self.render_value(d, i, row, cx),
            }))
            .child(
                button(("property-remove", i), "close.svg", false, t)
                    .debug_selector(move || format!("property-remove-{i}"))
                    .size(t.px(ROW))
                    .tab_stop(false)
                    .opacity(if row_on { 1. } else { 0. })
                    .group_hover("property-row", |s| s.opacity(1.))
                    .tooltip(tip(tr("Remove the property", "Supprimer la propriété"), keys::of(cx, &Remove), t))
                    .on_click(cx.listener(move |this, _, _, cx| this.remove(i, cx))),
            )
    }

    /// The row of a property being added: its name, with those other notes use under it, then its value.
    fn render_draft(&self, name: String, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let row = self.rows.len();
        let typed = |part| self.typed_here(row, part).map(|typing| typing.field.clone());
        let (naming, valuing) = (typed(Part::Name), typed(Part::Value));
        let hint = |field: &Entity<Field>, hint: &'static str| {
            field
                .read(cx)
                .text()
                .is_empty()
                .then(|| div().absolute().left(t.px(6.)).text_color(t.soft).whitespace_nowrap().child(hint))
        };
        let named = self.cell(row, Part::Name, naming.is_some()).map(|d| match &naming {
            Some(field) => {
                let hint = hint(field, tr("Name", "Nom"));
                d.text_color(t.text).child(field.clone()).children(hint)
            }
            None => d.child(div().min_w_0().truncate().child(name)),
        });
        let value = self.cell(row, Part::Value, valuing.is_some()).map(|d| match &valuing {
            Some(field) => {
                let hint = hint(field, tr("Value", "Valeur"));
                d.child(field.clone()).children(hint)
            }
            None => d,
        });
        let offered = self.offered(cx);
        div()
            .relative()
            .w_full()
            .px(t.px(8.))
            .flex()
            .items_start()
            .child(named)
            .child(value)
            .when(!offered.is_empty(), |d| d.child(self.render_offered(offered, cx)))
    }

    fn render_offered(&self, offered: Vec<String>, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        popover(t)
            .debug_selector(|| "property-names".into())
            .absolute()
            .top(t.px(ROW + 4.))
            .left(t.px(8.))
            .w(t.px(220.))
            .p(px(4.))
            .occlude()
            .children(offered.into_iter().enumerate().map(|(n, name)| {
                let on = self.pick == Some(n);
                div()
                    .id(("property-offer", n))
                    .debug_selector(move || format!("property-offer-{n}"))
                    .h(t.px(ROW))
                    .px(t.px(8.))
                    .flex()
                    .items_center()
                    .rounded(t.small())
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.selection).font_weight(FontWeight::MEDIUM))
                    .hover(|s| s.bg(t.hover))
                    // Before the field loses the keys, which would drop the row.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            window.prevent_default();
                            this.pick = Some(n);
                            this.done(window, cx);
                        }),
                    )
                    .child(div().min_w_0().truncate().child(name))
            }))
    }
}
