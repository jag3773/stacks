//! The one dialog over the page: opened, drawn, closed, and the keys given back to what had them.

use gpui::{AnyView, Div};

use super::*;
use crate::views::{
    library::{
        ask::Ask,
        dialog::{DialogEvent, Step},
        duplicates::Duplicates,
        inbox::InboxList,
        report::{Report, ReportView},
    },
    palette::Dismiss,
};

pub(super) struct OpenDialog {
    view: AnyView,
    focus: FocusHandle,
    /// What had the keys before.
    back: Option<FocusHandle>,
}

impl Shell {
    /// Shows `view` over the page, in place of the dialog that is there. It gets the keys.
    pub(super) fn show_dialog<V: Render + Focusable>(
        &mut self,
        view: &Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let had = match self.dialog.take() {
            Some(dialog) => dialog.back,
            // The palette goes away with the keys it had: they go back to the note.
            None => window.focused(cx).filter(|_| self.palette.take().is_none()),
        };
        let focus = view.focus_handle(cx);
        self.dialog = Some(OpenDialog { view: view.clone().into(), focus: focus.clone(), back: had });
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.take() else { return };
        match dialog.back {
            Some(back) => window.focus(&back, cx),
            None => self.focus_pane(self.active, window, cx),
        }
        cx.notify();
    }

    /// The dialog shown, if it is of this kind.
    pub(super) fn dialog_of<V: 'static>(&self) -> Option<Entity<V>> {
        self.dialog.as_ref()?.view.clone().downcast().ok()
    }

    /// `view` is still the dialog shown: an answer to it may close it, and no other.
    pub(super) fn shows_dialog(&self, view: gpui::EntityId) -> bool {
        self.dialog.as_ref().is_some_and(|dialog| dialog.view.entity_id() == view)
    }

    /// The keys stay in the dialog, whatever happens to the page under it.
    pub(super) fn hold_dialog(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &self.dialog else { return };
        // Its card holds its fields, as last drawn; before that, its own field has them.
        let inside = dialog.focus.is_focused(window) || self.dialog_area.contains_focused(window, cx);
        if !inside {
            window.focus(&dialog.focus, cx);
        }
    }

    /// Nothing was typed or chosen in the dialog shown: a click beside it closes it, as Escape does. In any other, the
    /// click would lose something.
    fn holds_nothing(&self) -> bool {
        self.dialog_of::<Ask>().is_some()
            || self.dialog_of::<ReportView>().is_some()
            || self.dialog_of::<InboxList>().is_some()
            || self.dialog_of::<Duplicates>().is_some()
    }

    pub(super) fn render_dialog(&self) -> Option<Div> {
        let dialog = self.dialog.as_ref()?;
        let (t, plain) = (self.theme, self.holds_nothing());
        Some(
            div()
                .absolute()
                .inset_0()
                .p(t.px(24.))
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .bg(gpui::black().opacity(if t.bg.l < 0.5 { 0.5 } else { 0.25 }))
                .track_focus(&self.dialog_area)
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    window.prevent_default();
                    // The second click of a double click that opened it does not close it.
                    if plain && event.click_count == 1 {
                        window.dispatch_action(Box::new(Dismiss), cx);
                    }
                })
                .child(dialog.view.clone()),
        )
    }

    /// Asks before `act`. `lines` say what will be done, `answer` is what the button says.
    pub(super) fn question(
        &mut self,
        title: &str,
        lines: &[&str],
        answer: &str,
        act: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Ask> {
        let theme = self.theme;
        let view = cx.new(|cx| Ask::new(title, lines, answer, theme, cx));
        cx.subscribe_in(&view, window, move |this, _, event, window, cx| match event {
            DialogEvent::Confirm => act(this, window, cx),
            DialogEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
        view
    }

    /// The same for commands that came with the vault: Enter alone does not let them run.
    pub(super) fn risky_question(
        &mut self,
        title: &str,
        lines: &[&str],
        act: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = self.question(title, lines, tr("Allow", "Autoriser"), act, window, cx);
        view.update(cx, |ask, _| ask.risky = true);
    }

    /// The question shown says where the work it began is, or why it failed.
    pub(super) fn answer_step(&self, step: Step, cx: &mut Context<Self>) {
        if let Some(view) = self.dialog_of::<Ask>() {
            view.update(cx, |ask, cx| {
                ask.step = step;
                cx.notify();
            });
        }
    }

    pub(super) fn show_report(&mut self, report: Report, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        let view = cx.new(|cx| ReportView::new(report, theme, cx));
        cx.subscribe_in(&view, window, |this, _, _: &DialogEvent, window, cx| this.close_dialog(window, cx)).detach();
        self.show_dialog(&view, window, cx);
    }
}
