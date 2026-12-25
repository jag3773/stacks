//! The top of the view: the title, the views of the base, the filter, and what the base asks that is not done.

use super::*;
use gpui::{Div, Stateful, div, svg};
use logic::lang::{quoted, tr};
use query::Unsupported;

use super::render::SIDE;
use crate::ui::{
    keys,
    widgets::{field_frame, tip, title_text},
};
use crate::views::library::dialog::button;

impl ListView {
    pub(super) fn render_head(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let title = self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let views = self.base.as_ref().map_or(&[][..], |base| &base.views);
        let pills = views.iter().enumerate().filter(|_| views.len() > 1).map(|(i, view)| {
            let name = if view.name.trim().is_empty() {
                format!("{} {}", tr("View", "Vue"), i + 1)
            } else {
                view.name.clone()
            };
            view_pill(i, name, i == self.view, t).on_click(cx.listener(move |this, _, window, cx| {
                this.show_view(i, cx);
                window.focus(&this.focus, cx);
            }))
        });
        let pills: Vec<_> = pills.collect();
        let alone = pills.is_empty();
        let field = self.filter.read(cx);
        let (typing, empty) = (field.focus_handle(cx).is_focused(window), field.text().is_empty());
        let filter = field_frame("base-filter", self.filter.clone(), typing, empty, tr("Filter", "Filtrer"), t)
            .flex_none()
            .w(t.px(200.))
            .max_w_full()
            .h(t.px(30.));
        let last = self.head_actions.len().saturating_sub(1);
        let actions = self.head_actions.iter().enumerate().map(|(at, action)| {
            let id = action.id;
            button(id, action.label.clone(), at == last, false, t).on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                cx.emit(ListEvent::Act(id, Vec::new()));
            }))
        });
        let actions: Vec<_> = actions.collect();
        let title = title_text(div().debug_selector(|| "base-title".into()), t, 24.).child(title);
        div()
            .flex_none()
            .px(t.px(SIDE))
            .pt(t.px(18.))
            .pb(t.px(12.))
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(t.px(8.))
                    // In a narrow page the buttons, then the filter, go under what they are beside.
                    .child(title.flex_1().min_w(t.px(100.)).truncate())
                    .children(actions),
            )
            .child(
                div()
                    .flex()
                    // The filter goes under the views when they would not have room for one.
                    .flex_wrap()
                    .items_start()
                    .gap(t.px(12.))
                    .when(!pills.is_empty(), |d| {
                        d.child(div().flex_1().min_w(t.px(100.)).flex().flex_wrap().gap(t.px(6.)).children(pills))
                    })
                    .when(alone, |d| d.justify_end())
                    .child(filter),
            )
    }

    /// What the base asks and is not done here, by name: nothing is left out in silence.
    pub(super) fn render_notice(&self) -> Option<Stateful<Div>> {
        let t = self.theme;
        let (mut filters, mut values, mut said) = (Vec::new(), Vec::new(), Vec::new());
        for what in &self.shown.rows.unsupported {
            match what {
                Unsupported::Filter(text) => filters.push(text.clone()),
                Unsupported::Value { id, .. } => {
                    let column = self.shown.rows.columns.iter().find(|column| column.id == *id);
                    values.push(column.map_or(id.clone(), |column| column.title.clone()));
                }
                Unsupported::Kind(kind) => said.push(format!(
                    "{} {} {}",
                    tr("The layout", "La disposition"),
                    quoted(kind),
                    tr("is not available yet: this is a table.", "n'est pas encore disponible : voici un tableau.")
                )),
            }
        }
        if !filters.is_empty() {
            said.push(format!("{} {}", tr("Filters not applied:", "Filtres non appliqués :"), filters.join(" · ")));
        }
        if !values.is_empty() {
            said.push(format!("{} {}", tr("Columns not computed:", "Colonnes non calculées :"), values.join(" · ")));
        }
        let all = said.join("\n");
        (!said.is_empty()).then(|| {
            div()
                .id("base-notice")
                .debug_selector(|| "base-notice".into())
                .flex_none()
                .mx(t.px(SIDE))
                .mb(t.px(8.))
                .px(t.px(10.))
                .py(t.px(6.))
                .rounded(t.band())
                .bg(t.code_bg)
                .flex()
                .gap(t.px(8.))
                .text_size(t.font_small())
                .text_color(t.soft)
                .tooltip(tip(all, String::new(), t))
                .child(svg().path("alert.svg").size(t.px(15.)).mt(t.px(1.)).flex_none().text_color(t.signal))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .children(said.into_iter().map(|line| div().truncate().child(line))),
                )
        })
    }
}

/// A view of the base: filled when it is the one shown.
fn view_pill(i: usize, name: String, on: bool, t: Theme) -> Stateful<Div> {
    div()
        .id(("base-view", i))
        .debug_selector(move || format!("base-view-{i}"))
        .h(t.px(30.))
        .px(t.px(12.))
        .max_w(t.px(260.))
        .flex()
        .items_center()
        .rounded(t.tab())
        .border_1()
        .border_color(if on { t.text } else { t.border })
        .cursor_pointer()
        .tab_index(0)
        .focus(|s| s.border_color(t.accent))
        .key_context(keys::context::BUTTON)
        .map(|d| if on { d.bg(t.text).text_color(t.bg) } else { d.hover(|s| s.bg(t.hover)) })
        .child(div().min_w_0().truncate().child(name))
}
