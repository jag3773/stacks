//! The control of each setting of the library, beside its name or under it.

use gpui::AnyElement;

use super::*;
use crate::ui::widgets::{choice, switch, text_button};
use library_settings::LibraryRow;
use library_settings_table::Kind;
use settings_page::Row;

impl Shell {
    /// What is beside the row's name, and what is under it.
    pub(super) fn render_library_control(
        &self,
        row: LibraryRow,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        let (t, key) = (self.theme, row.key());
        let note = self.library_note(row).map(|note| {
            let note = div().debug_selector(move || format!("settings-{key}-note")).child(note);
            note.text_size(t.font_small()).text_color(t.soft)
        });
        if let Some(edit) = self.render_setting_edit(row, window, cx) {
            return (None, Some(edit.into_any_element()));
        }
        // Not read yet, or they cannot be: the page says which over the first row.
        let Some(now) = self.library_value(row) else { return (None, None) };
        let named = move |id: &str| gpui::SharedString::from(format!("settings-{key}-{id}"));
        let control = match row.kind() {
            Kind::Switch | Kind::Automatic => {
                let held = matches!(row.kind(), Kind::Automatic) && note.is_some();
                let button = switch(named("switch"), now == "on" && !held, t)
                    .debug_selector(move || format!("settings-{key}-switch"))
                    .when(held, |d| d.opacity(0.5))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.settings.sel = Some(Row::Library(row));
                        this.library_press(row, window, cx);
                    }));
                return (Some(button.into_any_element()), note.map(IntoElement::into_any_element));
            }
            Kind::Choice(_) => {
                let pills = self.library_choices(row, &now).into_iter().enumerate().map(|(at, (value, label))| {
                    choice(named(&at.to_string()), label, value == now, t)
                        .debug_selector(move || format!("settings-{key}-{at}"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.settings.sel = Some(Row::Library(row));
                            this.set_library(row, value.clone(), window, cx);
                        }))
                });
                div().flex().flex_wrap().gap_1().children(pills).into_any_element()
            }
            Kind::Text | Kind::Lines | Kind::Folder => {
                let empty = now.is_empty();
                let shown = if empty { tr("Empty", "Vide").to_string() } else { now };
                div()
                    .id(named("value"))
                    .debug_selector(move || format!("settings-{key}-value"))
                    .w_full()
                    .px(t.px(10.))
                    .py(t.px(6.))
                    .rounded(t.small())
                    .border_1()
                    .border_color(t.border)
                    .bg(t.bg)
                    .cursor_text()
                    .hover(|s| s.border_color(t.dim))
                    .font_family(t.mono)
                    .text_size(t.font_small())
                    .text_color(if empty { t.soft } else { t.text })
                    .child(shown)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.library_press(row, window, cx);
                    }))
                    .into_any_element()
            }
        };
        let below = div().flex().flex_col().gap_1().child(control).children(note);
        (self.library_buttons(row, cx), Some(below.into_any_element()))
    }

    /// What some rows do beside being typed in.
    fn library_buttons(&self, row: LibraryRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = self.theme;
        let button =
            |id: &'static str, label: &'static str| text_button(id, label, t).debug_selector(move || id.into());
        if matches!(row.kind(), Kind::Folder) {
            let choose = button("settings-choose-folder", tr("Choose…", "Choisir…"));
            let choose =
                choose.on_click(cx.listener(move |this, _, window, cx| this.choose_library_folder(row, window, cx)));
            return Some(choose.into_any_element());
        }
        (row.key() == "library-base").then(|| {
            let make = button("settings-list-create", tr("Create", "Créer"))
                .on_click(cx.listener(|this, _, window, cx| this.create_library_list(window, cx)));
            let read = button("settings-list-read", tr("Read again…", "Relire…"))
                .on_click(cx.listener(|this, _, window, cx| this.read_library_list(window, cx)));
            div().flex().gap_1().child(read).child(make).into_any_element()
        })
    }

    fn choose_library_folder(&mut self, row: LibraryRow, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(row.name().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(folder) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| this.take_library_folder(row, &folder, window, cx)).ok();
            }
        })
        .detach();
    }

    /// The folder chosen in the system's own window: checked as one that is typed.
    pub(super) fn take_library_folder(
        &mut self,
        row: LibraryRow,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = folder.display().to_string();
        match self.check_setting(row, &folder) {
            Ok(()) => self.set_library(row, folder, window, cx),
            Err(why) => self.say(Tone::Failed, logic::lang::colon(row.name(), why), cx),
        }
    }

    /// Over the rows of the library: why they cannot be read, or that they are not yet.
    pub(super) fn library_settings_state(&self) -> Option<String> {
        if let Some(why) = self.library.fault() {
            return Some(why);
        }
        let wait = tr("The vault is still being read.", "Lecture du coffre en cours.");
        self.library.shelf.is_none().then(|| wait.to_string())
    }
}
