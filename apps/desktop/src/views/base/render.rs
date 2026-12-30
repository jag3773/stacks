//! The view drawn: what `head.rs` puts at the top, the table, the bar of the selected notes and the line at the bottom.

use super::*;
use gpui::{AnyElement, Bounds, Div, canvas, div, svg, uniform_list};
use logic::lang::{number, plural, tr};

use crate::{
    ui::{
        keys,
        widgets::{button, check_box, floating, text_button, tip},
    },
    views::palette::{Next, Prev},
};

/// Height of a row, and width of the column of boxes, at scale 1.
pub(super) const ROW: f32 = 40.;
pub(super) const BOXES: f32 = 52.;
/// Space at the sides of the page.
pub(super) const SIDE: f32 = 20.;

impl Render for ListView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hear_filter(window, cx);
        let t = self.theme;
        let body = match &self.base {
            Err(why) => self.render_said(
                "base-problem",
                tr("This base cannot be read", "Cette base ne peut pas être lue"),
                Some(why.clone()),
            ),
            Ok(_) if !self.shown.read => {
                self.render_said("base-loading", tr("Reading the notes…", "Lecture des notes…"), None)
            }
            Ok(_) => self.render_table(window, cx),
        };
        // Without the table, something still has the keys: the shortcuts of the window go through it.
        let body = match self.base.is_ok() && self.shown.read {
            true => body,
            false => Self::listen(div().track_focus(&self.focus).flex_1().min_h_0().flex().flex_col().child(body), cx)
                .into_any_element(),
        };
        div()
            .debug_selector(|| "base".into())
            .size_full()
            .flex()
            .flex_col()
            .text_size(t.font_body())
            .text_color(t.text)
            // Out of the filter, to the rows it kept.
            .on_action(cx.listener(|this, _: &Next, window, cx| window.focus(&this.focus, cx)))
            .on_action(cx.listener(|_, _: &Prev, _, _| {}))
            .child(self.render_head(window, cx))
            .children(self.render_notice())
            .child(body)
            .children((!self.selected.is_empty()).then(|| self.render_bar(cx)))
            .child(self.render_foot())
    }
}

impl ListView {
    fn render_table(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let held = self.focus.is_focused(window);
        let count = self.shown.lines.len();
        let empty = (count == 0).then(|| match self.shown.filter.trim().is_empty() {
            true => tr("No note in this view", "Aucune note dans cette vue"),
            false => tr("No note matches the filter", "Aucune note ne correspond au filtre"),
        });
        let rows = cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
            range.map(|line| this.render_line(line, held, cx)).collect()
        });
        let list = uniform_list("base-rows", count, rows).track_scroll(&self.list).flex_1().min_h_0().w_full();
        let least = self.wide_before(self.shown.rows.columns.len());
        let table =
            div().min_w(least).w_full().h_full().flex_none().flex().flex_col().child(self.render_titles(cx)).child(
                match empty {
                    Some(said) => self.render_said("base-empty", said, None),
                    None => list.into_any_element(),
                },
            );
        let body = div()
            .id("base-table")
            .debug_selector(|| "base-table".into())
            .track_focus(&self.focus)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_x_scroll()
            // A wheel turned down reads further: gpui would take it for a sideways one here.
            .restrict_scroll_to_axis()
            .track_scroll(&self.across)
            .child(table);
        Self::listen(body, cx).into_any_element()
    }

    fn render_titles(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let titles = self.shown.rows.columns.iter().enumerate().map(|(c, column)| {
            let sorted = self.sorted(c);
            self.frame(c)
                .id(("base-head", c))
                .debug_selector(move || format!("base-head-{c}"))
                .h_full()
                .flex()
                .items_center()
                .gap(t.px(4.))
                .cursor_pointer()
                .hover(|s| s.text_color(t.text))
                .when(sorted.is_some(), |d| d.text_color(t.text))
                .child(div().min_w_0().truncate().child(column.title.clone()))
                .children(sorted.map(|down| {
                    svg()
                        .path(if down { "c-down.svg" } else { "c-up.svg" })
                        .size(t.px(12.))
                        .flex_none()
                        .text_color(t.accent)
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.turn_sort(c, cx)))
        });
        div()
            .flex_none()
            .h(t.px(34.))
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.border)
            .text_size(t.font_small())
            .text_color(t.soft)
            .child(
                div()
                    .id("base-check-all")
                    .debug_selector(|| "base-check-all".into())
                    .w(t.px(BOXES))
                    .h_full()
                    .flex_none()
                    .pl(t.px(SIDE))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .tooltip(tip(tr("Select all", "Tout sélectionner"), keys::of(cx, &SelectAll), t))
                    .child(check_box(self.all, t))
                    .on_click(cx.listener(|this, _, _, cx| this.select_all(cx))),
            )
            .children(titles)
    }

    /// What there is to do with the selected notes, under the rows: over them, it would hide the last ones, which are
    /// often the next to tick.
    fn render_bar(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let count = self.selected.len();
        let said = plural(count, ("selected", "sélectionnée"), ("selected", "sélectionnées"));
        // One tells of all: nobody selects references and other notes to act on both.
        let own = self.own_actions.as_ref().zip(self.selected.iter().next());
        let own = own.filter(|((is, _), note)| is(note)).map(|((_, actions), _)| actions);
        let actions = own.unwrap_or(&self.actions).iter().map(|action| {
            let id = action.id;
            let button = text_button(id, action.label.clone(), t)
                .debug_selector(move || format!("base-act-{id}"))
                .h(t.px(30.))
                .gap(t.px(6.));
            if count < action.least {
                let more = tr("Select two notes or more", "Sélectionnez au moins deux notes");
                return button.opacity(0.45).cursor_default().tooltip(tip(more, String::new(), t));
            }
            button.tab_index(0).focus(|s| s.border_color(t.accent)).key_context(keys::context::BUTTON).on_click(
                cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    let notes = this.selected();
                    cx.emit(ListEvent::Act(id, notes));
                }),
            )
        });
        let bar = floating(t)
            .debug_selector(|| "base-bar".into())
            .max_w_full()
            .p(t.px(8.))
            .pl(t.px(16.))
            .max_w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(t.px(8.))
            .child(div().mr(t.px(8.)).whitespace_nowrap().child(format!("{} {said}", number(count))))
            .children(actions)
            .child(
                button("base-release", "close.svg", false, t)
                    .debug_selector(|| "base-release".into())
                    .tooltip(tip(tr("Clear the selection", "Effacer la sélection"), keys::of(cx, &Release), t))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.let_go(cx);
                    })),
            );
        // What floats over the page stays above the bar (`bar_reach`): it hears of another place.
        let (kept, view) = (self.bar.clone(), cx.entity().downgrade());
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let reach = window.viewport_size().height - bounds.top();
            if kept.replace(reach) != reach {
                let view = view.clone();
                cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()).unwrap_or_default());
            }
        };
        let measure = canvas(measure, |_, _, _, _| ()).absolute().inset_0();
        div().relative().flex_none().px(t.px(8.)).py(t.px(8.)).flex().justify_center().child(bar).child(measure)
    }

    fn render_foot(&self) -> Div {
        let t = self.theme;
        let (shown, total) = (self.shown.count, self.shown.rows.total);
        let notes = plural(total, ("note", "note"), ("notes", "notes"));
        let said = match shown == total {
            true => format!("{} {notes}", number(total)),
            false => format!("{} {} {} {notes}", number(shown), tr("of", "sur"), number(total)),
        };
        let name = self.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        div()
            .flex_none()
            .h(t.px(32.))
            .px(t.px(SIDE))
            .flex()
            .items_center()
            .justify_between()
            .gap(t.px(12.))
            .border_t_1()
            .border_color(t.border)
            .text_size(t.font_small())
            .text_color(t.soft)
            .child(div().min_w_0().truncate().child(name))
            .children(
                (self.shown.read && self.base.is_ok())
                    .then(|| div().debug_selector(|| "base-count".into()).flex_none().whitespace_nowrap().child(said)),
            )
    }

    /// A page with nothing to list, and why.
    fn render_said(&self, id: &'static str, said: &'static str, why: Option<SharedString>) -> AnyElement {
        let t = self.theme;
        let page = div()
            .debug_selector(move || id.into())
            .flex_1()
            .min_h_0()
            .px(t.px(SIDE))
            .py(t.px(28.))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(t.px(6.))
            .text_color(t.soft);
        match why {
            None => page.child(said),
            Some(why) => {
                page.child(div().text_color(t.text).child(said)).child(div().max_w(t.px(520.)).child(why)).child(tr(
                    "The view comes back when the file is corrected.",
                    "La vue revient quand le fichier est corrigé.",
                ))
            }
        }
        .into_any_element()
    }
}
