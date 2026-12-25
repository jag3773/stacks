//! What every dialog is drawn with: a card over the dimmed page, its title, its body that scrolls, one line that says
//! where the work is, its buttons. Tab goes round inside it.

use gpui::{
    AnimationExt, AnyElement, App, Div, Entity, FocusHandle, Focusable, MouseButton, SharedString, Stateful,
    Transformation, Window, div, percentage, prelude::*, relative, svg,
};

use crate::{
    actions::{FocusNext, FocusPrev},
    ui::{
        keys::context,
        theme::{RED, Theme, contrast},
        widgets::{field_frame, floating, title_text},
    },
    views::{
        field::Field,
        library::follow::{Body, Follow, Reached},
    },
};

/// Where the work of a dialog is.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// It waits for something to be typed or chosen.
    Idle,
    /// It reads or asks: Escape drops that.
    Loading(String),
    /// Why it did not work, and what to do next.
    Failed(String),
    /// All is there: the main button does it.
    Ready,
    /// It writes.
    Running(String),
}

/// What a dialog without an event of its own says.
pub enum DialogEvent {
    Confirm,
    Cancel,
}

/// Tab stops looked at to come back in the card: more than a window has.
const STOPS: usize = 2000;

fn go(card: &FocusHandle, next: bool, window: &mut Window, cx: &mut App) {
    for _ in 0..STOPS {
        if next {
            window.focus_next(cx)
        } else {
            window.focus_prev(cx)
        }
        if card.contains_focused(window, cx) {
            window.dispatch_action(Box::new(Reached), cx);
            return;
        }
    }
}

/// The card of the dialog `name`. `card` holds the keys when none of its fields does. The dialog adds what Enter
/// (`Confirm`, and `ConfirmAside` from a field of several lines) and Escape (`Dismiss`) do.
pub fn frame(
    name: &'static str,
    title: impl Into<SharedString>,
    body: impl IntoElement,
    step: &Step,
    buttons: Vec<AnyElement>,
    card: &FocusHandle,
    t: Theme,
) -> Stateful<Div> {
    let (next, back) = (card.clone(), card.clone());
    floating(t)
        .id(name)
        .debug_selector(move || format!("dialog-{name}"))
        .key_context(context::PALETTE)
        .track_focus(card)
        .on_action(move |_: &FocusNext, window, cx| go(&next, true, window, cx))
        .on_action(move |_: &FocusPrev, window, cx| go(&back, false, window, cx))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .w_full()
        .max_w(t.px(600.))
        .max_h(relative(0.95))
        .p(t.px(24.))
        .flex()
        .flex_col()
        .gap(t.px(16.))
        .text_size(t.font_body())
        .text_color(t.text)
        .child(title_text(div().flex_none(), t, 18.).child(title.into()))
        .child(Body(body.into_any_element()))
        .children(said(step, t))
        .child(div().flex_none().flex().flex_wrap().justify_end().gap(t.px(8.)).children(buttons))
}

/// The line that says where the work is.
fn said(step: &Step, t: Theme) -> Option<Div> {
    let line = |name: &'static str, icon: AnyElement, text: &str| {
        div()
            .debug_selector(move || name.into())
            .flex_none()
            .flex()
            .items_start()
            .gap(t.px(8.))
            .child(div().flex_none().mt(t.px(2.)).child(icon))
            .child(div().flex_1().min_w_0().child(text.to_string()))
    };
    let icon = |path: &'static str| svg().path(path).size(t.px(14.)).flex_none();
    match step {
        Step::Idle | Step::Ready => None,
        Step::Failed(why) => {
            Some(line("dialog-error", icon("alert.svg").text_color(t.hue(RED, t.bg)).into_any_element(), why))
        }
        Step::Loading(what) | Step::Running(what) => {
            if !t.motion {
                return Some(line("dialog-step", icon("spinner.svg").text_color(t.soft).into_any_element(), what));
            }
            let turning = gpui::Animation::new(std::time::Duration::from_secs(1)).repeat();
            let icon = icon("spinner.svg").text_color(t.soft).with_animation("dialog-spin", turning, |icon, delta| {
                icon.with_transformation(Transformation::rotate(percentage(delta)))
            });
            Some(line("dialog-step", icon.into_any_element(), what).text_color(t.soft))
        }
    }
}

/// A button of a dialog; `main`: what the dialog is for, in the signal colour. The caller adds the click, and says
/// with `off` that it has nothing to do yet.
pub fn button(id: &'static str, label: impl Into<SharedString>, main: bool, off: bool, t: Theme) -> Stateful<Div> {
    // The signal is a shape, never a text: the ink over it is whichever of the theme's own reads best.
    let ink =
        [t.text, t.bg, t.ground].into_iter().max_by(|a, b| contrast(*a, t.signal).total_cmp(&contrast(*b, t.signal)));
    let button = div()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .max_w_full()
        .h(t.px(34.))
        .px(t.px(14.))
        .flex()
        .items_center()
        .rounded(t.large())
        .border_1()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .map(|d| match main {
            true => d.bg(t.signal).border_color(t.signal).text_color(ink.unwrap_or(t.text)),
            false => d.border_color(t.border),
        })
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .child(div().min_w_0().truncate().child(label.into()));
    if off {
        return button.opacity(0.45);
    }
    button
        .cursor_pointer()
        .tab_index(0)
        .key_context(context::BUTTON)
        .focus(move |s| s.border_color(if main { t.text } else { t.accent }))
        .map(
            |d| if main { d.hover(|s| s.opacity(0.9)) } else { d.hover(|s| s.bg(t.hover)).active(|s| s.bg(t.pressed)) },
        )
}

/// The label over a field or a group of choices.
pub fn label(text: impl Into<SharedString>, t: Theme) -> Div {
    div().font_family(t.sans).text_size(t.font_small()).text_color(t.soft).child(text.into())
}

/// A field under its label.
pub fn labelled(
    id: &'static str,
    name: impl Into<SharedString>,
    hint: &'static str,
    field: &Entity<Field>,
    t: Theme,
    window: &Window,
    cx: &App,
) -> Div {
    let read = field.read(cx);
    let (on, empty) = (read.focus_handle(cx).is_focused(window), read.text().is_empty());
    let frame = field_frame(id, field.clone(), on, empty, hint, t).flex_none().w_full().h(t.px(36.)).followed();
    div().flex().flex_col().gap(t.px(6.)).child(label(name, t)).child(frame)
}
