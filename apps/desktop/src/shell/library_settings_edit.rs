//! A text of the library's settings, typed in its row: Enter saves it, Escape gives it up, leaving it saves it.

use gpui::{Entity, Subscription};

use super::*;
use crate::views::{
    field::{Field, FieldEvent},
    library::lines::{Lines, LinesEvent},
    palette::ConfirmAside,
};
use library_settings::LibraryRow;
use library_settings_table::Kind;

#[derive(Clone)]
enum Input {
    Line(Entity<Field>),
    Lines(Entity<Lines>),
}

pub(super) struct SettingEdit {
    pub(super) row: LibraryRow,
    input: Input,
    /// Round the input: the keys leave it when they leave the last of its fields.
    area: FocusHandle,
    /// Why the text cannot be saved.
    pub(super) refused: Option<String>,
    _heard: [Subscription; 2],
}

impl SettingEdit {
    pub(super) fn set_theme(&self, theme: Theme, cx: &mut Context<Shell>) {
        match &self.input {
            Input::Line(field) => field.update(cx, |field, cx| field.set_theme(theme, cx)),
            Input::Lines(lines) => lines.update(cx, |lines, cx| lines.set_theme(theme, cx)),
        }
    }
}

impl Shell {
    pub(super) fn edit_setting(&mut self, row: LibraryRow, now: &str, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        let (input, focus, heard) = if matches!(row.kind(), Kind::Lines) {
            let lines = cx.new(|cx| Lines::new(now, "", "", theme, window, cx));
            let heard = cx.subscribe_in(&lines, window, |this, _, event, window, cx| match event {
                LinesEvent::Changed => this.setting_typed(),
                LinesEvent::Cancel => this.drop_setting(window, cx),
            });
            let focus = lines.focus_handle(cx);
            (Input::Lines(lines), focus, heard)
        } else {
            let field = cx.new(|cx| Field::new(now, theme, cx).scrolling());
            field.update(cx, |field, cx| field.select_all(cx));
            let heard = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
                FieldEvent::Changed => this.setting_typed(),
                FieldEvent::Done => this.save_setting(window, cx),
                FieldEvent::Cancel => this.drop_setting(window, cx),
            });
            let focus = field.focus_handle(cx);
            (Input::Line(field), focus, heard)
        };
        let area = cx.focus_handle();
        let left = cx.on_focus_out(&area, window, |this, _, window, cx| {
            // Another window in front takes nothing away.
            if window.is_window_active() {
                this.leave_setting(window, cx);
            }
        });
        self.settings.edit = Some(SettingEdit { row, input, area, refused: None, _heard: [heard, left] });
        self.settings.sel = Some(settings_page::Row::Library(row));
        window.focus(&focus, cx);
        cx.notify();
    }

    fn setting_typed(&mut self) {
        if let Some(edit) = &mut self.settings.edit {
            edit.refused = None;
        }
    }

    fn typed_setting(&self, cx: &App) -> Option<(LibraryRow, String)> {
        let edit = self.settings.edit.as_ref()?;
        let text = match &edit.input {
            Input::Line(field) => field.read(cx).text().trim().to_string(),
            Input::Lines(lines) => lines.read(cx).text(cx),
        };
        Some((edit.row, text))
    }

    /// Why a text cannot be this setting, here: a folder that is to be outside the vault is not in it.
    pub(super) fn check_setting(&self, row: LibraryRow, text: &str) -> Result<(), String> {
        row.check(text)?;
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.into());
        let inside = |vault: &PathBuf| real(Path::new(text.trim())).starts_with(real(vault));
        if matches!(row.kind(), Kind::Folder) && !text.trim().is_empty() && self.vault.as_ref().is_some_and(inside) {
            return Err(tr(
                "This folder is in the vault. Choose one outside it.",
                "Ce dossier est dans le coffre. Choisissez-en un hors du coffre.",
            )
            .into());
        }
        Ok(())
    }

    /// Enter: saved, or the row says why not and stays open.
    pub(super) fn save_setting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((row, text)) = self.typed_setting(cx) else { return };
        if let Err(why) = self.check_setting(row, &text) {
            if let Some(edit) = &mut self.settings.edit {
                edit.refused = Some(why);
            }
            return cx.notify();
        }
        self.drop_setting(window, cx);
        self.set_library(row, text, window, cx);
    }

    /// Escape: as it was.
    fn drop_setting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.edit = None;
        window.focus(&self.settings.focus, cx);
        cx.notify();
    }

    /// The keys went elsewhere: saved, or a message says why it is as it was.
    pub(super) fn leave_setting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((row, text)) = self.typed_setting(cx) else { return };
        self.settings.edit = None;
        match self.check_setting(row, &text) {
            Ok(()) => self.set_library(row, text, window, cx),
            Err(why) => self.say(Tone::Failed, logic::lang::colon(row.name(), why), cx),
        }
        cx.notify();
    }

    /// The field of the row being typed in.
    pub(super) fn render_setting_edit(
        &self,
        row: LibraryRow,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let t = self.theme;
        let edit = self.settings.edit.as_ref().filter(|edit| edit.row == row)?;
        let input = match &edit.input {
            Input::Line(field) => {
                let (on, empty) = (field.focus_handle(cx).is_focused(window), field.read(cx).text().is_empty());
                let frame = crate::ui::widgets::field_frame("settings-edit", field.clone(), on, empty, "", t);
                frame.w_full().flex_none().h(t.px(32.)).into_any_element()
            }
            Input::Lines(lines) => div()
                .debug_selector(|| "settings-edit".into())
                .on_action(cx.listener(|this, _: &ConfirmAside, window, cx| this.save_setting(window, cx)))
                .child(lines.clone())
                .into_any_element(),
        };
        let refused = edit.refused.clone().map(|why| {
            div()
                .debug_selector(|| "settings-refused".into())
                .text_size(t.font_small())
                .text_color(t.hue(crate::ui::theme::RED, t.bg))
                .child(why)
        });
        Some(div().track_focus(&edit.area).font_family(t.mono).flex().flex_col().gap_1().child(input).children(refused))
    }
}
