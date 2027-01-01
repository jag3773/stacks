//! The rules of this device: a box for each kind of file, and every rule as a line to edit, add, move or remove. None is
//! hidden, those of the start included. Nothing is applied before the user says so, with Enter or « Done »: what a rule
//! lets through is sent at once, and cannot be taken back.

use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, Window, div, prelude::*};
use logic::{lang::tr, sync::filter};

use super::mark;
use crate::{
    ui::{
        theme::Theme,
        widgets::{check_box, field_frame},
    },
    views::{
        field::{Field, FieldEvent},
        library::{
            dialog::{Step, button, frame, label},
            follow::Follow,
            parts::aside,
        },
        palette::{Confirm, Dismiss},
    },
};

/// The kinds a rule names: its word, and what it is called.
pub const KINDS: [(&str, &str, &str); 5] = [
    ("note", "Notes", "Notes"),
    ("pdf", "PDF", "PDF"),
    ("image", "Pictures", "Images"),
    ("media", "Sound and video", "Son et vidéo"),
    ("other", "Other files", "Autres fichiers"),
];

pub enum RulesEvent {
    /// The editor closes if they are good, and is told why not otherwise (`RulesEditor::refused`).
    Apply(Vec<String>),
    /// The editor closes, and the rules stay as they were.
    Leave,
}

pub struct RulesEditor {
    card: FocusHandle,
    lines: Vec<Entity<Field>>,
    applied: Vec<String>,
    /// The defaults took the place of the user's own rules.
    defaults: bool,
    warn: Box<dyn Fn(Vec<String>) -> Option<&'static str>>,
    warning: Option<&'static str>,
    pub step: Step,
    theme: Theme,
}

impl EventEmitter<RulesEvent> for RulesEditor {}

impl Focusable for RulesEditor {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.card.clone()
    }
}

/// The rule that leaves a kind out.
fn rule_of(kind: &str) -> String {
    format!("type:{kind}")
}

impl RulesEditor {
    /// `warn` says what to be careful of with the rules as they are typed.
    pub fn new(
        rules: &[String],
        warn: impl Fn(Vec<String>) -> Option<&'static str> + 'static,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> RulesEditor {
        let (card, warning) = (cx.focus_handle(), warn(rules.to_vec()));
        let (lines, applied) = (Vec::new(), rules.to_vec());
        let mut this = RulesEditor {
            card,
            lines,
            applied,
            defaults: false,
            warn: Box::new(warn),
            warning,
            step: Step::Idle,
            theme,
        };
        this.lines = rules.iter().map(|rule| this.line(rule, window, cx)).collect();
        this
    }

    fn line(&self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<Field> {
        let theme = self.theme;
        let field = cx.new(|cx| Field::new(text, theme, cx).scrolling().in_form());
        cx.subscribe_in(&field, window, |this: &mut Self, _, event, _, cx| match event {
            FieldEvent::Changed => this.changed(cx),
            FieldEvent::Done => this.apply(cx),
            FieldEvent::Cancel => this.leave(cx),
        })
        .detach();
        field
    }

    /// The rules as they are typed. An empty line is not one.
    fn typed(&self, cx: &gpui::App) -> Vec<String> {
        let lines = self.lines.iter().map(|line| line.read(cx).text().to_string());
        lines.filter(|line| !line.trim().is_empty()).collect()
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        (self.warning, self.step) = ((self.warn)(self.typed(cx)), Step::Idle);
        cx.notify();
    }

    /// Why the rules were not taken.
    pub fn refused(&mut self, why: String, cx: &mut Context<Self>) {
        self.step = Step::Failed(why);
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let rules = self.typed(cx);
        cx.emit(RulesEvent::Apply(rules));
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        cx.emit(RulesEvent::Leave);
    }

    /// This device has files of this kind.
    fn has(&self, kind: &str, cx: &gpui::App) -> bool {
        !self.lines.iter().any(|line| line.read(cx).text().trim().eq_ignore_ascii_case(&rule_of(kind)))
    }

    fn flip(&mut self, kind: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.has(kind, cx) {
            // First, so that a line that brings files back still does: the last one that fits decides.
            true => {
                let line = self.line(&rule_of(kind), window, cx);
                self.lines.insert(0, line);
            }
            false => {
                let rule = rule_of(kind);
                self.lines.retain(|line| !line.read(cx).text().trim().eq_ignore_ascii_case(&rule));
            }
        }
        self.changed(cx);
    }

    fn shift(&mut self, at: usize, up: bool, cx: &mut Context<Self>) {
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(to) = to.filter(|to| *to < self.lines.len()) {
            self.lines.swap(at, to);
            self.changed(cx);
        }
    }

    fn render_line(&self, at: usize, t: Theme, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let field = &self.lines[at];
        let (on, empty) = (field.focus_handle(cx).is_focused(window), field.read(cx).text().is_empty());
        let frame = field_frame("sync-rule-field", field.clone(), on, empty, "Drafts/", t);
        div()
            .debug_selector(move || format!("sync-rule-{at}"))
            .flex()
            .items_center()
            .gap(t.px(4.))
            .child(frame.flex_1().min_w_0().h(t.px(30.)).font_family(t.mono).followed())
            .child(
                mark(format!("sync-rule-up-{at}"), "c-up.svg", t)
                    .on_click(cx.listener(move |this, _, _, cx| this.shift(at, true, cx))),
            )
            .child(
                mark(format!("sync-rule-down-{at}"), "c-down.svg", t)
                    .on_click(cx.listener(move |this, _, _, cx| this.shift(at, false, cx))),
            )
            .child(mark(format!("sync-rule-remove-{at}"), "close.svg", t).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.lines.remove(at);
                    // The keys were on the line that is gone.
                    window.focus(&this.card, cx);
                    this.changed(cx);
                },
            )))
    }

    fn render_kinds(&self, t: Theme, cx: &mut Context<Self>) -> gpui::Div {
        let boxes = KINDS.iter().map(|&(kind, en, fr)| {
            div()
                .id(kind)
                .debug_selector(move || format!("sync-kind-{kind}"))
                .flex()
                .items_center()
                .gap(t.px(8.))
                .p(t.px(4.))
                .rounded(t.small())
                .border_1()
                .border_color(gpui::transparent_black())
                .cursor_pointer()
                .tab_index(0)
                .key_context(crate::ui::keys::context::BUTTON)
                .focus(move |s| s.border_color(t.accent))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(check_box(self.has(kind, cx), t))
                .child(tr(en, fr))
                .followed()
                .on_click(cx.listener(move |this, _, window, cx| this.flip(kind, window, cx)))
        });
        let boxes: Vec<_> = boxes.collect();
        let title = tr("Kinds of files this device syncs", "Sortes de fichiers que cet appareil synchronise");
        let row = div().flex().flex_wrap().gap(t.px(10.)).children(boxes);
        div().flex().flex_col().gap(t.px(6.)).child(label(title, t)).child(row)
    }
}

impl Render for RulesEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let why = tr(
            "One rule a line; the last one that fits a file decides. Drafts/ leaves out a folder, /Archive/ the one at the top, *.psd files by name, ext:mp4 an extension, larger:50MB large files; !Drafts/keep.md brings back. A file left out stays where it is, here and on the other devices.",
            "Une règle par ligne ; la dernière qui convient à un fichier décide. Brouillons/ exclut un dossier, /Archives/ celui du haut du coffre, *.psd des fichiers par leur nom, ext:mp4 une extension, larger:50MB les gros fichiers ; !Brouillons/garder.md fait revenir. Un fichier exclu reste où il est, ici et sur les autres appareils.",
        );
        let lines: Vec<_> = (0..self.lines.len()).map(|at| self.render_line(at, t, window, cx)).collect();
        let warning = self.warning.map(|warning| {
            let line = div().debug_selector(|| "sync-rules-warning".into());
            line.p(t.px(8.))
                .rounded(t.small())
                .border_1()
                .border_color(t.hue(crate::ui::theme::RED, t.bg))
                .child(warning)
        });
        let waits = match () {
            _ if self.typed(cx) == self.applied => None,
            _ if self.defaults => Some(tr(
                "The defaults take the place of your own rules, and the files those left out are sent. \"Done\" applies it, Escape leaves the rules as they were.",
                "Les règles par défaut remplacent les vôtres, et les fichiers que celles-ci excluaient sont envoyés. « Terminé » l'applique, Échap laisse les règles comme elles étaient.",
            )),
            _ => Some(tr(
                "These changes are not applied yet. \"Done\" applies them, Escape leaves the rules as they were. Files they no longer leave out are sent at once.",
                "Ces changements ne sont pas encore appliqués. « Terminé » les applique, Échap laisse les règles comme elles étaient. Les fichiers qu'elles n'excluent plus sont envoyés aussitôt.",
            )),
        };
        let waits = waits.map(|text| div().debug_selector(|| "sync-rules-waits".into()).child(text));
        let body = div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .child(self.render_kinds(t, cx))
            .child(aside(why, t))
            .child(div().flex().flex_col().gap(t.px(4.)).children(lines))
            .children(waits)
            .children(warning);
        let buttons = vec![
            button(
                "sync-rules-defaults",
                tr("Put the defaults back", "Remettre les règles par défaut"),
                false,
                false,
                t,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.card, cx);
                let rules = filter::Rules::defaults();
                this.lines = rules.iter().map(|rule| this.line(rule, window, cx)).collect();
                this.defaults = true;
                this.changed(cx);
            }))
            .into_any_element(),
            button("sync-rules-add", tr("Add a rule", "Ajouter une règle"), false, false, t)
                .on_click(cx.listener(|this, _, window, cx| {
                    let line = this.line("", window, cx);
                    window.focus(&line.focus_handle(cx), cx);
                    this.lines.push(line);
                    cx.notify();
                }))
                .into_any_element(),
            button("dialog-confirm", tr("Done", "Terminé"), true, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.apply(cx)))
                .into_any_element(),
        ];
        let title = tr("What this device syncs", "Ce que cet appareil synchronise");
        frame("sync-rules", title, body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.apply(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.leave(cx)))
    }
}
