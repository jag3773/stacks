mod hold;

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tone {
    Info,
    Done,
    Failed,
    Busy,
}

pub(super) struct Toast {
    pub(super) id: usize,
    pub(super) said: usize,
    pub(super) tone: Tone,
    pub(super) text: String,
    pub(super) undo: Option<Undo>,
    pub(super) offer: Option<Offer>,
    pub(super) job: Option<usize>,
    pub(super) stay: Option<hold::Stay>,
    pub(super) place: hold::Place,
}

impl Toast {
    pub(super) fn new(id: usize, tone: Tone, text: String) -> Self {
        Self { id, said: id, tone, text, undo: None, offer: None, job: None, stay: None, place: hold::Place::default() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Undo {
    PutBack(PathBuf, PathBuf),
    Import,
    Library(::library::library::Kept),
    TrashNew(PathBuf, String),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Offer {
    CheckTablet,
    ReviewCommand,
    ShowInbox,
    AddAddress(store::VaultPath),
    ShowMessages,
    ExportOver,
}

pub(super) const TOAST: Duration = Duration::from_secs(4);
pub(super) const FAILED: Duration = Duration::from_secs(12);
const WAY_BACK: Duration = Duration::from_secs(60);

const BOTTOM: Pixels = px(54.);

impl Shell {
    pub(super) fn say(&mut self, tone: Tone, text: impl Into<String>, cx: &mut Context<Self>) {
        self.say_undoable(tone, text, None, cx);
    }

    pub(super) fn keep(&mut self, file: config::File, text: &str, cx: &mut Context<Self>) {
        if let Err(e) = config::save(file, text) {
            self.say(
                Tone::Failed,
                format!(
                    "{} ({}): {e}",
                    tr("Settings not saved", "Réglages non enregistrés"),
                    config::path(file).display()
                ),
                cx,
            );
        }
    }

    pub(super) fn say_undoable(
        &mut self,
        tone: Tone,
        text: impl Into<String>,
        undo: Option<(PathBuf, PathBuf)>,
        cx: &mut Context<Self>,
    ) {
        self.say_with(tone, text, undo.map(|(from, to)| Undo::PutBack(from, to)), cx);
    }

    pub(super) fn say_with(&mut self, tone: Tone, text: impl Into<String>, undo: Option<Undo>, cx: &mut Context<Self>) {
        self.say_all(tone, text.into(), undo, None, cx);
    }

    pub(super) fn say_offering(&mut self, tone: Tone, text: impl Into<String>, offer: Offer, cx: &mut Context<Self>) {
        self.say_all(tone, text.into(), None, Some(offer), cx);
    }

    pub(super) fn say_all(
        &mut self,
        tone: Tone,
        text: String,
        undo: Option<Undo>,
        offer: Option<Offer>,
        cx: &mut Context<Self>,
    ) {
        self.toasts.retain(|t| t.job.is_some() || t.tone != Tone::Busy);
        let read = TOAST + Duration::from_millis(40 * text.chars().count().saturating_sub(40) as u64);
        let lasts = match (&undo, tone) {
            (_, Tone::Busy) => None,
            _ if offer.is_some() => Some(WAY_BACK),
            (Some(Undo::Library(_) | Undo::Import | Undo::TrashNew(..)), _) => Some(WAY_BACK),
            (_, Tone::Failed) => Some(FAILED),
            (Some(Undo::PutBack(..)), _) => Some(read.max(FAILED)),
            (None, _) => Some(read),
        };
        self.toasted += 1;
        let repeated = |t: &Toast| {
            let holds = matches!(t.undo, Some(Undo::Library(_)));
            tone == Tone::Failed && t.tone == Tone::Failed && t.text == text && !holds
        };
        if let Some(at) = self.toasts.iter().position(repeated) {
            let toast = &mut self.toasts[at];
            (toast.undo, toast.offer, toast.said) = (undo, offer, self.toasted);
            return self.renew_toast(at, lasts, cx);
        }
        self.push_toast(Toast { undo, offer, ..Toast::new(self.toasted, tone, text) }, lasts, cx);
    }

    fn undo(&mut self, undo: Undo, window: &mut Window, cx: &mut Context<Self>) {
        match undo {
            Undo::PutBack(from, to) => self.put_back(&from, &to, cx),
            Undo::Import => self.undo_import(window, cx),
            Undo::Library(kept) => self.take_back(kept, window, cx),
            Undo::TrashNew(note, text) => self.trash_new(&note, &text, cx),
        }
    }

    fn take_offer(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        match offer {
            Offer::CheckTablet => self.check_tablet(window, cx),
            Offer::ReviewCommand => self.with_command(window, cx, |_, _, _| {}),
            Offer::ShowInbox => self.show_inbox(window, cx),
            Offer::AddAddress(clip) => self.add_address(&clip, window, cx),
            Offer::ShowMessages => self.show_messages(window, cx),
            Offer::ExportOver => self.export_bibliography(window, cx),
        }
    }

    pub(super) fn answer_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answered = self.toasts.iter().enumerate().filter(|(_, t)| t.undo.is_some() || t.offer.is_some());
        let Some((at, _)) = answered.max_by_key(|(_, t)| t.said) else {
            return self.say(Tone::Info, tr("No message offers anything", "Aucun message ne propose rien"), cx);
        };
        let toast = self.toasts.remove(at);
        match (toast.undo, toast.offer) {
            (Some(undo), _) => self.undo(undo, window, cx),
            (None, Some(offer)) => self.take_offer(offer, window, cx),
            (None, None) => {}
        }
        cx.notify();
    }

    pub(super) fn dismiss_failures(&mut self) {
        self.toasts.retain(|t| t.tone != Tone::Failed || t.undo.is_some());
    }

    pub(super) fn calm(&mut self) {
        self.dismiss_failures();
    }

    pub(super) fn forget_import(&mut self) {
        self.toasts.retain(|t| t.undo != Some(Undo::Import));
    }

    #[cfg(test)]
    pub(super) fn told(&self, tone: Tone, part: &str) -> bool {
        self.toasts.iter().any(|t| t.tone == tone && t.text.contains(part))
    }
}

pub(super) fn status_card(t: Theme) -> Div {
    crate::ui::widgets::floating(t)
        .occlude()
        .pl_3()
        .pr_2()
        .py_1p5()
        .text_size(t.font_body())
        .flex()
        .items_center()
        .gap_3()
}

impl Shell {
    fn toasts_lift(&self, cx: &App) -> Pixels {
        let usual = self.theme.px(62.) - px(20.);
        let alone = self.alone();
        let lowest = self.layout.rects().into_iter().filter(|(group, rect)| match alone {
            Some(alone) => alone == *group,
            None => rect.bottom() > 1. - 1e-3,
        });
        let shown = lowest.filter_map(|(group, _)| self.panes.get(self.groups.get(group)?.shown));
        let shown = shown.filter(|_| self.nav.panel() != Panel::Full);
        let lifts = shown.map(|pane| match pane.list_view() {
            Some(_) if pane.listed() || pane.figure().is_some() => usual,
            Some(list) => list.read(cx).bar_reach() - BOTTOM,
            None if pane.shows_note() => usual + self.theme.px(pane.editor.read(cx).bar_rise()),
            None => usual,
        });
        lifts.fold(usual, Pixels::max)
    }

    pub(super) fn render_toasts(&self, cx: &mut Context<Self>) -> Vec<Div> {
        if self.toasts.is_empty() {
            return Vec::new();
        }
        let (t, lift) = (self.theme, self.toasts_lift(cx));
        let places = hold::places(&self.toasts, cx);
        let last = places.len();
        let mut listens = Some(self.hear_pointer(places.iter().map(|(_, place)| place.clone()).collect(), cx));
        places
            .iter()
            .map(|(id, place)| {
                let Some(toast) = self.toasts.iter().find(|toast| toast.id == *id) else {
                    let size = place.get().size;
                    return div().occlude().w(size.width).h(size.height).flex_none();
                };
                let id = toast.id;
                let (icon, color) = match toast.tone {
                    Tone::Info => ("info.svg", t.soft),
                    Tone::Done => ("check.svg", t.hue(ui::theme::GREEN, t.bg)),
                    Tone::Failed => ("alert.svg", t.hue(ui::theme::RED, t.bg)),
                    Tone::Busy => ("spinner.svg", t.soft),
                };
                let icon = svg().path(icon).size(t.px(14.)).flex_none().text_color(color);
                let icon = match toast.tone {
                    Tone::Busy => icon
                        .with_animation(
                            ("toast-spin", id),
                            Animation::new(Duration::from_secs(1)).repeat(),
                            |icon, delta| icon.with_transformation(Transformation::rotate(percentage(delta))),
                        )
                        .into_any_element(),
                    _ => icon.into_any_element(),
                };
                let card = status_card(t)
                    .debug_selector(move || format!("toast-card-{id}"))
                    .min_w_0()
                    .max_w(t.px(440.))
                    .child(icon)
                    .child(div().debug_selector(move || format!("toast-{id}")).min_w_0().child(toast.text.clone()));
                if let Some(job) = toast.job {
                    if !self.library.jobs.can_stop(job) {
                        return card;
                    }
                    let stop = ui::widgets::text_button(("toast-stop", id), tr("Stop", "Arrêter"), t)
                        .debug_selector(|| "toast-stop".into())
                        .tab_index(0)
                        .key_context(ui::keys::context::BUTTON)
                        .focus(|s| s.border_color(t.accent))
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(cx.listener(move |this, _, window, cx| this.stop_job(job, window, cx)));
                    return card.child(stop);
                }
                let act = |name: &'static str, label: &'static str| {
                    div()
                        .id((name, id))
                        .debug_selector(move || name.into())
                        .flex_none()
                        .px_2()
                        .rounded(t.small())
                        .text_color(t.accent)
                        .hover(|s| s.bg(t.hover))
                        .child(label)
                };
                card.cursor_pointer()
                    .children(toast.undo.clone().map(|undo| {
                        act("toast-undo", tr("Undo", "Annuler")).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.toasts.retain(|t| t.id != id);
                                this.undo(undo.clone(), window, cx);
                                cx.stop_propagation();
                            }),
                        )
                    }))
                    .children(toast.offer.clone().map(|offer| {
                        let label = match offer {
                            Offer::CheckTablet | Offer::ReviewCommand | Offer::ExportOver => tr("Review", "Examiner"),
                            Offer::ShowInbox | Offer::ShowMessages => tr("Show", "Afficher"),
                            Offer::AddAddress(_) => tr("Add the address", "Ajouter l'adresse"),
                        };
                        act("toast-offer", label).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.toasts.retain(|t| t.id != id);
                                this.take_offer(offer.clone(), window, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }),
                        )
                    }))
                    .child(svg().path("close.svg").size(t.px(14.)).flex_none().text_color(t.soft))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.toasts.retain(|t| t.id != id);
                            cx.notify();
                        }),
                    )
            })
            .zip(&places)
            .enumerate()
            .map(|(nth, (card, (_, place)))| {
                let place = place.clone();
                let row = div().w_full().flex().justify_end().child(card).children(listens.take());
                let row = row.on_children_prepainted(move |drawn, _, _| place.set(drawn[0]));
                row.when(nth + 1 == last, |row| row.mb(lift))
            })
            .collect()
    }
}
