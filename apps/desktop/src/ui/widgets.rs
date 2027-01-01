use gpui::{
    AnyView, App, Context, Div, InteractiveElement, MouseButton, SharedString, Stateful, Window, div, prelude::*, svg,
};

use crate::ui::theme::Theme;
use logic::lang::tr;
use logic::search::{FindOption, FindOptions};

gpui::actions!(widgets, [Press]);

pub fn button(id: impl Into<gpui::ElementId>, icon: &'static str, active: bool, t: Theme) -> Stateful<Div> {
    button_turned(id, icon, active, false, t)
}

pub fn button_turned(
    id: impl Into<gpui::ElementId>,
    icon: &'static str,
    active: bool,
    turned: bool,
    t: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(t.px(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(t.small())
        .cursor_pointer()
        .tab_index(0)
        .focus(|s| s.border_2().border_color(t.accent))
        .key_context(super::keys::context::BUTTON)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .hover(|s| s.bg(t.hover))
        .active(|s| s.bg(t.pressed))
        .when(active, |d| d.bg(t.selection))
        .child(
            svg()
                .path(icon)
                .size(t.px(16.))
                .flex_none()
                .when(turned, |s| {
                    s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))
                })
                .text_color(if active { t.accent } else { t.soft }),
        )
}

pub fn keycaps(keys: &str, t: Theme, on: bool) -> Div {
    let text = || div().text_size(t.px(11.5)).text_color(if on { t.text } else { t.soft });
    let mut row = div().flex().items_center().gap(t.px(3.));
    for (i, keys) in keys.split(" / ").enumerate() {
        row = row.children((i > 0).then(|| text().child("/")));
        row = row.children(logic::commands::keycaps(keys).into_iter().map(|key| {
            text()
                .min_w(t.px(20.))
                .px(t.px(6.))
                .rounded(t.small())
                .flex()
                .justify_center()
                .bg(if on { t.panel.opacity(0.7) } else { t.code_bg })
                .child(key)
        }));
    }
    row
}

pub struct Tip {
    label: SharedString,
    keys: String,
    theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .px_2()
            .py(t.px(3.))
            .rounded(t.small())
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .shadow(t.lifted())
            .text_size(t.font_small())
            .text_color(t.text)
            .flex()
            .items_center()
            .gap_2()
            .child(self.label.clone())
            .child(keycaps(&self.keys, t, false))
    }
}

pub fn tip(
    label: impl Into<SharedString>,
    keys: String,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let label = label.into();
    move |_, cx| cx.new(|_| Tip { label: label.clone(), keys: keys.clone(), theme }).into()
}
pub fn sheet(t: Theme) -> Div {
    div().bg(t.bg).rounded(t.sheet()).shadow(t.lifted()).overflow_hidden()
}

pub fn floating(t: Theme) -> Div {
    div().bg(t.bg).rounded(t.sheet()).border_1().border_color(t.border).shadow(t.floating())
}

pub fn popover(t: Theme) -> Div {
    div().bg(t.panel).rounded(t.large()).border_1().border_color(t.border).shadow(t.floating())
}

pub fn pill(t: Theme, on: bool) -> Div {
    div()
        .flex()
        .items_center()
        .px(t.px(10.))
        .rounded(t.small())
        .text_color(if on { t.accent } else { t.soft })
        .when(on, |d| d.bg(t.pill_tint()))
}

pub fn choice(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, on: bool, t: Theme) -> Stateful<Div> {
    pill(t, on)
        .id(id)
        .h(t.px(26.))
        .border_1()
        .border_color(if on { t.accent.opacity(0.5) } else { t.border })
        .cursor_pointer()
        .text_size(t.font_small())
        .when(!on, |d| d.hover(|s| s.bg(t.hover).text_color(t.text)))
        .child(label.into())
}

pub fn switch(id: impl Into<gpui::ElementId>, on: bool, t: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .w(t.px(32.))
        .h(t.px(18.))
        .p(t.px(2.))
        .rounded_full()
        .flex()
        .items_center()
        .when(on, |d| d.justify_end())
        .bg(if on { t.accent } else { t.border })
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .child(div().size(t.px(14.)).rounded_full().bg(t.bg))
}

pub fn check_box(on: bool, t: Theme) -> Div {
    div()
        .size(t.px(15.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(t.small())
        .border_1()
        .border_color(if on { t.accent } else { t.line })
        .when(on, |d| d.bg(t.accent).child(svg().path("check.svg").size(t.px(13.)).flex_none().text_color(t.bg)))
}

pub fn card(id: impl Into<gpui::ElementId>, on: bool, t: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .rounded(t.large())
        .border_1()
        .border_color(if on { t.accent } else { t.border })
        .when(on, |d| d.bg(t.pill_tint()))
        .cursor_pointer()
        .when(!on, |d| d.hover(|s| s.bg(t.hover)))
        .overflow_hidden()
}

pub fn text_button(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, t: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(t.px(26.))
        .px(t.px(10.))
        .flex()
        .items_center()
        .rounded(t.small())
        .border_1()
        .border_color(t.border)
        .cursor_pointer()
        .text_size(t.font_small())
        .text_color(t.text)
        .hover(|s| s.bg(t.hover))
        .active(|s| s.bg(t.pressed))
        .child(label.into())
}

pub fn passage_tint(t: Theme, on: bool) -> gpui::Hsla {
    if on { t.accent.opacity(PASSAGE_ON) } else { t.pill_tint() }
}

const PASSAGE_ON: f32 = 0.12;

pub fn title_text<E: gpui::Styled>(e: E, t: Theme, size: f32) -> E {
    e.font_family(crate::ui::assets::TITLE).font_weight(gpui::FontWeight::BOLD).text_size(t.px(size)).text_color(t.text)
}

pub fn page_head(t: Theme, id: &'static str, size: f32, title: String, summary: String) -> Div {
    div()
        .debug_selector(move || format!("{id}-header"))
        .flex()
        .items_baseline()
        .gap_3()
        .child(
            title_text(div().debug_selector(move || format!("{id}-title")).min_w_0().truncate(), t, size).child(title),
        )
        .child(
            div()
                .debug_selector(move || format!("{id}-summary"))
                .flex_none()
                .max_w_full()
                .truncate()
                .text_color(t.soft)
                .child(summary),
        )
}

pub fn band(t: Theme) -> Div {
    div().bg(t.code_bg).rounded(t.band())
}

pub fn icon_button(id: &'static str, icon: &'static str, over: gpui::Hsla, t: Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .size(t.px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(over))
        .active(|s| s.bg(t.pressed))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(svg().path(icon).size(t.px(16.)).flex_none().text_color(t.text))
}

pub fn drag_window<E: InteractiveElement>(element: E) -> E {
    element
        .on_mouse_down(MouseButton::Left, |e, window, _| {
            if e.click_count == 2 { window.zoom_window() } else { window.start_window_move() }
        })
        .on_mouse_down(MouseButton::Right, |e, window, _| window.show_window_menu(e.position))
}

pub fn field_frame(
    id: &'static str,
    field: impl IntoElement,
    on: bool,
    empty: bool,
    hint: &'static str,
    t: Theme,
) -> Div {
    div()
        .debug_selector(move || id.to_string())
        .flex_1()
        .min_w(t.px(80.))
        .h(t.px(26.))
        .px_2()
        .rounded(t.small())
        .border_1()
        .bg(t.bg)
        .border_color(if on { t.accent } else { t.border })
        .relative()
        .flex()
        .items_center()
        .overflow_hidden()
        .child(field)
        .when(empty, |d| d.child(div().absolute().left_2().text_color(t.soft).child(hint)))
}

pub fn toggle(
    id: &'static str,
    label: &'static str,
    on: bool,
    name: &'static str,
    keys: String,
    t: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex_none()
        .h(t.px(26.))
        .min_w(t.px(26.))
        .px_1p5()
        .rounded(t.small())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(if on { t.accent } else { t.soft })
        .when(on, |d| d.bg(t.selection))
        .hover(|s| s.bg(t.hover))
        .tooltip(tip(name, keys, t))
        .child(label)
}

pub fn find_toggles<F>(
    ids: [&'static str; 3],
    options: FindOptions,
    keys: [String; 3],
    t: Theme,
    flip: impl Fn(FindOption) -> F,
) -> [Stateful<Div>; 3]
where
    F: Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
{
    use FindOption::*;
    let [case, word, regex] = [
        (Case, "Aa", tr("Match case", "Respecter la casse")),
        (Word, "\u{201c}ab\u{201d}", tr("Whole words", "Mots entiers")),
        (Regex, ".*", tr("Regular expression", "Expression régulière")),
    ];
    let mut keys = keys.into_iter();
    [(case, ids[0]), (word, ids[1]), (regex, ids[2])].map(|((option, label, name), id)| {
        toggle(id, label, options.is(option), name, keys.next().unwrap(), t).on_click(flip(option))
    })
}

pub fn group_header(
    id: impl Into<gpui::ElementId>,
    name: impl Into<SharedString>,
    count: usize,
    folded: bool,
    t: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .h(t.px(26.))
        .px_1()
        .flex()
        .items_center()
        .gap_1()
        .rounded(t.small())
        .cursor_pointer()
        .text_size(t.font_body())
        .hover(|s| s.bg(t.hover))
        .child(
            svg()
                .path(if folded { "chevron-right.svg" } else { "chevron-down.svg" })
                .size(t.px(14.))
                .flex_none()
                .text_color(t.soft),
        )
        .child(div().flex_1().min_w_0().truncate().text_color(t.text).child(name.into()))
        .child(div().flex_none().text_size(t.px(11.5)).text_color(t.soft).child(count.to_string()))
}

pub const FADE: std::time::Duration = std::time::Duration::from_millis(130);

pub const FLASH: std::time::Duration = std::time::Duration::from_millis(1500);

pub fn fade_in(
    element: impl IntoElement + Styled + 'static,
    id: impl Into<gpui::ElementId>,
    t: &Theme,
) -> gpui::AnyElement {
    use gpui::{Animation, AnimationExt, ease_out_quint};
    match t.motion {
        true => element
            .with_animation(id, Animation::new(FADE).with_easing(ease_out_quint()), |e, delta| e.opacity(delta))
            .into_any_element(),
        false => element.into_any_element(),
    }
}
