//! What some work left to look at: a line, then lists under their titles. It can be copied.

use gpui::{ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*};
use logic::lang::{number, tr};

use super::dialog::{DialogEvent, Step, button, frame};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss},
};

/// Lines of a section that are drawn; the copy has them all.
const SHOWN: usize = 200;

pub struct Report {
    pub title: String,
    pub line: String,
    /// Each with its title.
    pub sections: Vec<(String, Vec<String>)>,
}

impl Report {
    /// All of it, as Markdown.
    fn text(&self) -> String {
        let section = |(title, lines): &(String, Vec<String>)| {
            let lines: Vec<String> = lines.iter().map(|line| format!("- {line}")).collect();
            format!("\n## {title}\n\n{}\n", lines.join("\n"))
        };
        format!("# {}\n\n{}\n{}", self.title, self.line, self.sections.iter().map(section).collect::<String>())
    }
}

pub struct ReportView {
    focus: FocusHandle,
    report: Report,
    copied: bool,
    theme: Theme,
}

impl EventEmitter<DialogEvent> for ReportView {}

impl Focusable for ReportView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ReportView {
    #[cfg(test)]
    pub fn text(&self) -> String {
        self.report.text()
    }

    pub fn new(report: Report, theme: Theme, cx: &mut Context<Self>) -> ReportView {
        ReportView { focus: cx.focus_handle(), report, copied: false, theme }
    }
}

impl Render for ReportView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let sections = self.report.sections.iter().map(|(title, lines)| {
            let more = lines.len().saturating_sub(SHOWN);
            div()
                .flex()
                .flex_col()
                .gap(t.px(4.))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title.clone()))
                .children(lines.iter().take(SHOWN).map(|line| div().text_color(t.soft).child(line.clone())))
                .when(more > 0, |d| d.child(format!("{} {} {}", tr("and", "et"), number(more), tr("more", "de plus"))))
        });
        let body = div().flex().flex_col().gap(t.px(14.)).child(self.report.line.clone()).children(sections);
        let copy = if self.copied { tr("Copied", "Copié") } else { tr("Copy", "Copier") };
        let buttons = vec![
            button("dialog-copy", copy, false, false, t)
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(this.report.text()));
                    this.copied = true;
                    cx.notify();
                }))
                .into_any_element(),
            button("dialog-confirm", tr("Close", "Fermer"), true, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Cancel)))
                .into_any_element(),
        ];
        frame("report", self.report.title.clone(), body, &Step::Ready, buttons, &self.focus, t)
            .on_action(cx.listener(|_, _: &Confirm, _, cx| cx.emit(DialogEvent::Cancel)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(DialogEvent::Cancel)))
    }
}
