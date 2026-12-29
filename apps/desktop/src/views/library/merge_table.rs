//! The properties where duplicates disagree, the values side by side: one of them is kept.

use std::collections::BTreeSet;

use gpui::{Context, Div, MouseButton, Stateful, div, prelude::*};
use logic::lang::tr;

use super::{dialog::label, merge::Merge, parts::aside};
use crate::ui::{keys::context, widgets::card};

/// Lines of a long value that are shown, such as an abstract.
const LINES: usize = 5;

impl Merge {
    /// One value of a property, in the note `name`. `from`: the plan of that note, none for the note that stays.
    fn value(
        &self,
        row: usize,
        property: &str,
        name: &str,
        value: String,
        from: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let on = self.taken.get(property).copied() == from;
        let id = format!("merge-{row}-{}", from.map_or("kept".into(), |at| at.to_string()));
        let property = property.to_string();
        card(gpui::SharedString::from(id.clone()), on, t)
            .debug_selector(move || id)
            .flex_1()
            .min_w(t.px(180.))
            .px(t.px(10.))
            .py(t.px(6.))
            .tab_index(0)
            .key_context(context::BUTTON)
            .focus(move |s| s.border_color(t.text))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(aside(name.to_string(), t).truncate())
            .child(div().line_clamp(LINES).child(value))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.writing() {
                    return;
                }
                match from {
                    Some(at) => this.taken.insert(property.clone(), at),
                    None => this.taken.remove(&property),
                };
                cx.notify();
            }))
    }

    /// Nothing when the notes agree.
    pub(super) fn table(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let keep = self.kept()?.stem().to_string();
        let plans = self.plans();
        let mut seen = BTreeSet::new();
        let mut all = plans.iter().flat_map(|plan| &plan.conflicts).collect::<Vec<_>>();
        all.retain(|c| seen.insert(c.property.as_str()));
        if all.is_empty() {
            return None;
        }
        let mut rows = Vec::new();
        for (row, conflict) in all.into_iter().enumerate() {
            let property = &conflict.property;
            let mut cells = vec![self.value(row, property, &keep, conflict.kept.text(), None, cx)];
            for (at, plan) in plans.iter().enumerate() {
                if let Some(theirs) = plan.conflicts.iter().find(|c| c.property == *property) {
                    cells.push(self.value(row, property, plan.drop.stem(), theirs.other.text(), Some(at), cx));
                }
            }
            let cells = div().flex().flex_wrap().gap(t.px(8.)).children(cells);
            rows.push(div().flex().flex_col().gap(t.px(4.)).child(label(property.clone(), t)).child(cells));
        }
        let about =
            tr("The notes disagree: choose what to keep.", "Les notes ne sont pas d'accord : choisissez quoi garder.");
        let table = div().debug_selector(|| "merge-table".into()).flex().flex_col().gap(t.px(10.));
        Some(table.child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(about)).children(rows))
    }
}
