//! The dialogs of Stacks Sync. Each keeps what is typed in it and says what to do by its events; the shell asks the
//! engine (`shell/sync_*.rs`).

pub mod access;
pub mod guest;
pub mod host;
pub mod rules;
pub mod setup;

use gpui::{Context, Div, Entity, MouseButton, SharedString, Stateful, div, prelude::*, svg};

use super::{
    field::{Field, FieldEvent},
    library::parts::{aside, knob},
};
use crate::ui::{keys::context, theme::Theme};

/// What the fields of a form tell it.
trait Form: Sized + 'static {
    fn changed(&mut self, cx: &mut Context<Self>);
    fn confirm(&mut self, cx: &mut Context<Self>);
    fn cancel(&mut self, cx: &mut Context<Self>);
}

/// A field of a form. `secret`: a key is typed in it.
fn field<F: Form>(text: &str, secret: bool, theme: Theme, cx: &mut Context<F>) -> Entity<Field> {
    let field = cx.new(|cx| match secret {
        true => Field::secret(theme, cx).in_form(),
        false => Field::new(text, theme, cx).scrolling().in_form(),
    });
    cx.subscribe(&field, |this: &mut F, _, event, cx| match event {
        FieldEvent::Changed => this.changed(cx),
        FieldEvent::Done => this.confirm(cx),
        FieldEvent::Cancel => this.cancel(cx),
    })
    .detach();
    field
}

/// The switch that lets a server without post-quantum encryption in, and what it means. The caller adds the click to
/// the switch through `flip`.
fn classical(on: bool, t: Theme, flip: impl FnOnce(Stateful<Div>) -> Stateful<Div>) -> Div {
    use logic::lang::tr;
    let name =
        tr("Accept a server without post-quantum encryption", "Accepter un serveur sans chiffrement post-quantique");
    let said = tr(
        "Your files are sealed against a quantum computer in any case. This is about the connection around them: without it, someone who records it today could one day learn the ID of your access key, never the secret one, and the sizes of what you send.",
        "Vos fichiers sont scellés contre un ordinateur quantique dans tous les cas. Il s'agit ici de la connexion autour d'eux : sans elle, quelqu'un qui l'enregistre aujourd'hui pourrait un jour connaître l'identifiant de votre clé d'accès, jamais la clé secrète, et la taille de ce que vous envoyez.",
    );
    let text = div().flex_1().min_w_0().flex().flex_col().gap(t.px(4.)).child(name).child(aside(said, t));
    div().flex().items_start().gap(t.px(12.)).child(text).child(flip(knob("sync-classical", on, t)))
}

/// The number both screens show, large enough to be read from one to the other.
fn number(number: &str, t: Theme) -> Div {
    div()
        .debug_selector(|| "sync-number".into())
        .flex()
        .justify_center()
        .py(t.px(8.))
        .font_family(t.mono)
        .text_size(t.px(32.))
        .child(number.to_string())
}

/// A button that is only an icon, reached with Tab. The caller adds the click.
fn mark(id: String, icon: &'static str, t: Theme) -> Stateful<Div> {
    let name = SharedString::from(id.clone());
    div()
        .id(name)
        .debug_selector(move || id)
        .flex_none()
        .size(t.px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(t.small())
        .border_1()
        .border_color(gpui::transparent_black())
        .cursor_pointer()
        .tab_index(0)
        .key_context(context::BUTTON)
        .focus(move |s| s.border_color(t.accent))
        .hover(|s| s.bg(t.hover))
        .active(|s| s.bg(t.pressed))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .child(svg().path(icon).size(t.px(14.)).flex_none().text_color(t.soft))
}
