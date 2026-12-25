//! Small parts several dialogs share.

use gpui::{Div, MouseButton, SharedString, Stateful, div, prelude::*};
use logic::lang::{number, tr};

use super::follow::Follow;
use crate::ui::{
    keys::context,
    theme::Theme,
    widgets::{choice, switch},
};

/// One of several choices, reached with Tab. The caller adds the click.
pub fn pick(id: impl Into<SharedString>, name: impl Into<SharedString>, on: bool, t: Theme) -> Stateful<Div> {
    let id = id.into();
    choice(id.clone(), name, on, t)
        .debug_selector(move || id.to_string())
        .tab_index(0)
        .key_context(context::BUTTON)
        .focus(move |s| s.border_color(t.accent))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .followed()
}

/// A switch reached with Tab. The caller adds the click.
pub fn knob(id: impl Into<SharedString>, on: bool, t: Theme) -> Stateful<Div> {
    let id = id.into();
    switch(id.clone(), on, t)
        .debug_selector(move || id.to_string())
        .tab_index(0)
        .key_context(context::BUTTON)
        .border_1()
        .border_color(gpui::transparent_black())
        .focus(move |s| s.border_color(t.text))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .followed()
}

/// A small line that says more of what is over it.
pub fn aside(text: impl Into<SharedString>, t: Theme) -> Div {
    div().text_size(t.font_small()).text_color(t.soft).child(text.into())
}

/// `and 35 more`, when there are.
pub fn more(count: usize, shown: usize, t: Theme) -> Option<Div> {
    let left = count.saturating_sub(shown);
    (left > 0).then(|| aside(format!("{} {} {}", tr("and", "et"), number(left), tr("more", "de plus")), t))
}
