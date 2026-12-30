//! A row of the table: the box that selects it, then one cell per column, drawn as its value reads best.

use super::*;
use gpui::{AnyElement, ClickEvent, Div, ElementId, FontWeight, Stateful, div, px, svg};
use logic::{front::is_date, lang::tr};

use crate::{ui::widgets::check_box, views::properties::pieces};
use render::{BOXES, ROW};

impl ListView {
    /// The least width of a column, in pixels: they share what the window has beyond.
    pub(super) fn wide(&self, column: usize) -> gpui::Pixels {
        let em = self.shown.columns.get(column).map_or(4., |look| look.wide);
        px(em * f32::from(self.theme.font_body())) + self.theme.px(2. * PAD)
    }

    /// Where a column begins, in pixels.
    pub(super) fn wide_before(&self, column: usize) -> gpui::Pixels {
        (0..column).fold(self.theme.px(BOXES), |x, column| x + self.wide(column))
    }

    /// The frame of a cell, of the head as of the rows. Long columns take more of the room there is.
    pub(super) fn frame(&self, column: usize) -> Div {
        let wide = self.wide(column);
        div().flex_grow(f32::from(wide)).flex_shrink_0().flex_basis(wide).w(wide).min_w_0().px(self.theme.px(PAD))
    }

    pub(super) fn render_line(&self, line: usize, held: bool, cx: &mut Context<Self>) -> AnyElement {
        match self.shown.lines.get(line) {
            Some(Line::Row(row)) => self.render_row(line, *row, held, cx).into_any_element(),
            Some(Line::Group(group, count)) => self.render_group(*group, *count).into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn render_group(&self, group: usize, count: usize) -> Div {
        let t = self.theme;
        let name = self.shown.rows.groups[group].value.text();
        let bare = pieces(&name).into_iter().map(|(shown, _)| shown).collect::<String>();
        let name = if bare.trim().is_empty() { tr("No value", "Sans valeur").to_string() } else { bare };
        div()
            .debug_selector(move || format!("base-group-{group}"))
            .h(t.px(ROW))
            .w_full()
            .px(t.px(20.))
            .pb(t.px(6.))
            .flex()
            .items_end()
            .gap(t.px(8.))
            .border_b_1()
            .border_color(t.border)
            .child(div().font_weight(FontWeight::MEDIUM).text_color(t.text).child(name))
            .child(div().text_size(t.font_small()).text_color(t.soft).child(logic::lang::number(count)))
    }

    fn render_row(&self, line: usize, row: usize, held: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let row = &self.shown.rows.rows[row];
        let (on, here) = (self.selected.contains(&row.path), self.at.0 == line);
        let cells = (0..row.cells.len()).map(|c| self.render_cell(line, c, row, held && here && self.at.1 == c, cx));
        let cells: Vec<_> = cells.collect();
        div()
            .id(("base-row", line))
            .debug_selector(move || format!("base-row-{line}"))
            .h(t.px(ROW))
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.border)
            .hover(|s| s.bg(t.hover))
            .when(on, |d| d.bg(t.pressed))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                this.commit(cx);
                window.focus(&this.focus, cx);
                let held = e.modifiers();
                match (held.shift, held.secondary(cx)) {
                    (true, _) => this.extend(line, cx),
                    (_, true) => this.toggle(line, cx),
                    _ => {
                        (this.at.0, this.anchor) = (line, None);
                        cx.notify();
                    }
                }
            }))
            .child(
                div()
                    .id(("base-check", line))
                    .debug_selector(move || format!("base-check-{line}"))
                    .w(t.px(BOXES))
                    .h_full()
                    .flex_none()
                    .pl(t.px(20.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .child(check_box(on, t))
                    .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        this.commit(cx);
                        window.focus(&this.focus, cx);
                        if e.modifiers().shift { this.extend(line, cx) } else { this.toggle(line, cx) }
                    })),
            )
            .children(cells)
    }

    /// A click opens the note from its name, rewrites a property, and only takes the keys to the others. With Shift or
    /// the secondary key it is for the row; with both, the note opens to the side, as a link does in the text.
    fn render_cell(&self, line: usize, c: usize, row: &Row, here: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let column = &self.shown.rows.columns[c];
        // Without a column that opens it, the first one does.
        let opens = column.opens() || (c == 0 && !self.shown.rows.columns.iter().any(query::Column::opens));
        let edits = !opens && column.property().is_some();
        let typing = self
            .typing
            .as_ref()
            .filter(|typing| typing.note == row.path && Some(typing.property.as_str()) == column.property());
        let (value, look) = (self.value(row, c), &self.shown.columns[c]);
        let frame = self
            .frame(c)
            .id(ElementId::NamedInteger("base-cell".into(), (line * 1000 + c) as u64))
            .debug_selector(move || format!("base-cell-{line}-{c}"))
            .h_full()
            .flex()
            .items_center()
            .border_1()
            .border_color(if here || typing.is_some() { t.accent } else { gpui::transparent_black() });
        if let Some(typing) = typing {
            return frame.bg(t.bg).text_color(t.text).child(typing.field.clone());
        }
        frame
            .text_color(if opens { t.text } else { t.soft })
            .when(opens, |d| d.font_weight(FontWeight::MEDIUM).cursor_pointer().hover(|s| s.text_color(t.accent)))
            .when(edits, |d| d.cursor_text())
            .when(look.codes, |d| d.font_family(t.mono).text_size(t.font_small()))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                let held = e.modifiers();
                this.at.1 = c;
                let aside = opens && held.shift && held.secondary(cx);
                if !aside && (held.secondary(cx) || held.shift || !(opens || edits)) {
                    // The row takes it: it is selected, or has the keys.
                    return;
                }
                cx.stop_propagation();
                this.commit(cx);
                (this.at.0, this.anchor) = (line, None);
                window.focus(&this.focus, cx);
                if edits {
                    return this.edit(window, cx);
                }
                if let Some(row) = this.row_at(line) {
                    let note = row.path.clone();
                    cx.emit(ListEvent::Open(note, aside));
                }
            }))
            .child(if edits && look.boxes && value.is_empty() {
                // Neither yes nor no yet: paler than a box that says no.
                div().child(check_box(false, t).opacity(0.5))
            } else {
                self.render_value((line, c), value, opens, cx)
            })
    }

    fn render_value(&self, at: (usize, usize), value: &PropertyValue, plain: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let texts = match value {
            PropertyValue::Bool(on) => return div().child(check_box(*on, t)),
            PropertyValue::List(items) => items.join(", "),
            other => other.text().replace('\n', " "),
        };
        let line = div().min_w_0().flex().items_center().whitespace_nowrap().overflow_hidden();
        if plain {
            let shown = pieces(&texts).into_iter().map(|(shown, _)| shown).collect::<String>();
            return line.child(div().min_w_0().truncate().child(shown));
        }
        let date = matches!(value, PropertyValue::Text(text) if is_date(text));
        line.when(date, |d| {
            d.child(svg().path("c-calendar.svg").size(t.px(14.)).mr(t.px(6.)).flex_none().text_color(t.soft))
        })
        .children(pieces(&texts).into_iter().enumerate().map(|(n, (shown, link))| {
            let Some(link) = link else { return div().min_w_0().truncate().child(shown).into_any_element() };
            div()
                .id(ElementId::NamedInteger("base-link".into(), ((at.0 * 1000 + at.1) * 100 + n) as u64))
                .debug_selector(move || format!("base-link-{}-{}-{n}", at.0, at.1))
                .min_w_0()
                .truncate()
                .cursor_pointer()
                // Quiet until it is pointed at: a column of links is a column of names first.
                .hover(|s| s.text_color(t.accent).underline())
                .on_click(cx.listener(move |_, e: &ClickEvent, _, cx| {
                    let held = e.modifiers();
                    if held.shift && !held.secondary(cx) {
                        // A range of rows: the row takes it.
                        return;
                    }
                    // The link opens; its cell is not typed in.
                    cx.stop_propagation();
                    cx.emit(ListEvent::Follow(link.clone(), held.shift));
                }))
                .child(shown)
                .into_any_element()
        }))
    }
}

/// Space on each side of a cell, at scale 1.
const PAD: f32 = 8.;
