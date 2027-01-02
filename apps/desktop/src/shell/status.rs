use super::*;
use crate::ui::widgets::{button, sheet, tip};

const STATUS: f32 = 32.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Saved {
    Yes,
    Soon,
    No,
}

impl Saved {
    fn label(self) -> &'static str {
        match self {
            Saved::Yes => tr("All changes saved", "Tout est enregistré"),
            Saved::Soon => tr("Saving…", "Enregistrement…"),
            Saved::No => tr("Not saved", "Non enregistré"),
        }
    }
}

impl Shell {
    pub(super) fn saved(&self) -> Option<Saved> {
        let pane = self.pane();
        match (pane.dirty, pane.stuck) {
            (true, true) => Some(Saved::No),
            (true, false) => Some(Saved::Soon),
            (false, _) => pane.path.as_ref().map(|_| Saved::Yes),
        }
    }

    pub(super) fn pane_sheet(
        &self,
        group: usize,
        lit: bool,
        tabs: Stateful<Div>,
        area: gpui::AnyElement,
        status: Option<Div>,
    ) -> gpui::AnyElement {
        let t = self.theme;
        sheet(t)
            .debug_selector(move || format!("sheet-{group}"))
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(tabs)
            .child(area)
            .children(status)
            .when(lit, |d| {
                d.child(
                    div()
                        .debug_selector(|| "pane-active".into())
                        .absolute()
                        .inset_0()
                        .rounded(t.sheet())
                        .border_1()
                        .border_color(t.accent.opacity(0.3)),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_status(&self, group: usize, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let board = self.board_shown(cx);
        let note = self.pane().shows_note() && self.pane().file().is_none() && self.pane().figure().is_none();
        let image = self.pane().file().is_some_and(|file| matches!(file.kind, FileKind::Image));
        if !note && !board && !image {
            return None;
        }
        let saved = self.saved().filter(|_| !image);
        let counts = (note && !board).then(|| self.pane().editor.update(cx, |editor, _| editor.counts()));
        let vim = (note && !board).then(|| self.pane().editor.read(cx).vim_status()).flatten();
        let boards = note && kanban::is_board(self.pane().editor.read(cx).text());
        let talk = self.pane().said.len();
        let share = !self.share_choices(self.active, cx).is_empty();
        let line = div()
            .debug_selector(move || format!("status-{group}"))
            .flex_none()
            .w_full()
            .h(t.px(STATUS))
            .pl(t.px(18.))
            .pr(t.px(8.))
            .flex()
            .items_center()
            .gap(t.px(4.))
            .overflow_hidden()
            .border_t_1()
            .border_color(t.border)
            .text_size(t.font_small())
            .text_color(t.soft)
            .children(vim.as_ref().map(|vim| {
                let mode = div().debug_selector(|| "vim-mode".into()).flex_none().pr(t.px(12.));
                mode.text_color(t.accent).child(vim.mode)
            }))
            .child(
                div()
                    .debug_selector(|| "saved".into())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(saved == Some(Saved::No), |d| d.text_color(t.hue(crate::ui::theme::RED, t.bg)))
                    .map(|d| match vim.as_ref().and_then(|vim| vim.prompt.as_ref().or(vim.said.as_ref())) {
                        Some(line) => d.text_color(t.text).child(line.clone()),
                        None => d.children(saved.map(Saved::label)),
                    }),
            )
            .children(vim.filter(|vim| !vim.keys.is_empty()).map(|vim| {
                let keys = div().debug_selector(|| "vim-keys".into()).flex_none().px_2();
                keys.font_family(t.mono).text_color(t.text).child(vim.keys)
            }))
            .children(self.sync_line(cx))
            .children(
                counts.map(|counts| div().debug_selector(|| "counts".into()).min_w_0().px_2().truncate().child(counts)),
            )
            .when(note && talk > 0 && !board, |d| d.child(self.comments_button(talk, cx)))
            .when(boards, |d| d.child(self.board_button(board, cx)))
            .when(share, |d| {
                d.child(
                    button("copy-all", if self.copied { "check.svg" } else { "export.svg" }, false, t)
                        .debug_selector(|| "copy-all".into())
                        .size(t.px(28.))
                        .tooltip(tip(tr("Share / Export", "Partager / Exporter"), keys::of(cx, &ShareDocument), t))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.keys_to(group, window, cx);
                            this.show_share(window, cx)
                        })),
                )
            });
        Some(line)
    }

    fn sync_line(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (t, said) = (self.theme, self.stacks_said()?);
        let line = div().id("status-sync").debug_selector(|| "status-sync".into());
        let line = line.min_w_0().max_w(t.px(260.)).px_2().truncate().cursor_pointer().hover(|s| s.text_color(t.text));
        let stopped = said.mood == sync_state::Mood::Stopped;
        let line = line.when(stopped, |d| d.text_color(t.hue(crate::ui::theme::RED, t.bg)));
        let text = logic::lang::colon("Sync", said.text);
        Some(line.child(text).on_click(cx.listener(|this, _, window, cx| this.show_stacks(window, cx))))
    }

    pub(super) fn keys_to(&mut self, group: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let elsewhere = self.group() != group;
        if elsewhere {
            self.focus_group(group, window, cx);
        }
        elsewhere
    }

    fn comments_button(&self, count: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let (t, group) = (self.theme, self.group());
        button("comments-toggle", "i-chat.svg", !self.comments_shut, t)
            .debug_selector(|| "comments-toggle".into())
            .tooltip(tip(tr("Comments of the note", "Commentaires de la note"), String::new(), t))
            .w_auto()
            .px(t.px(6.))
            .gap(t.px(4.))
            .child(
                div()
                    .debug_selector(|| "comments-badge".into())
                    .min_w(t.px(9.))
                    .flex()
                    .justify_center()
                    .text_color(if self.comments_shut { t.soft } else { t.accent })
                    .child(render::badge_label(count)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.comments_shut = !this.keys_to(group, window, cx) && !this.comments_shut;
                cx.notify();
            }))
    }

    fn board_button(&self, board: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let (t, group) = (self.theme, self.group());
        let said = if board { tr("Show the text", "Voir le texte") } else { tr("Show the board", "Voir le tableau") };
        button("board-toggle", "board.svg", board, t)
            .debug_selector(|| "board-toggle".into())
            .tooltip(tip(said, String::new(), t))
            .when(board, |d| d.w_auto().px_2().gap_1().text_color(t.accent).child(tr("Text", "Texte")))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.keys_to(group, window, cx);
                this.toggle_board(window, cx)
            }))
    }
}
