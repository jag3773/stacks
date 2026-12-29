//! The library's settings on the settings page: `.stacks/library.json`, which only the library writes. A row shows
//! what will be written while it is, and what the file says once it was refused.

use ::library::{properties::PropertyKey, settings::Settings, traits::LibraryError};
use host::Shelf;

use super::*;
use crate::views::library::dialog::Step;
use library_settings_table::{Kind, PROPERTIES, Spec, TABLE};

/// One row: a setting of the table, or, after them, the property that holds a field of a source.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct LibraryRow(u8);

impl LibraryRow {
    pub(super) const COUNT: usize = TABLE.len() + PropertyKey::ALL.len();

    pub(super) const fn at(place: usize) -> LibraryRow {
        LibraryRow(place as u8)
    }

    pub(super) fn named(key: &str) -> Option<LibraryRow> {
        (0..Self::COUNT).map(Self::at).find(|row| row.key() == key)
    }

    /// The setting, or the field.
    fn is(self) -> Result<&'static Spec, PropertyKey> {
        let at = usize::from(self.0);
        TABLE.get(at).ok_or_else(|| PropertyKey::ALL[at - TABLE.len()])
    }

    pub(super) fn key(self) -> &'static str {
        self.is().map_or_else(PropertyKey::as_str, |spec| spec.key)
    }

    pub(super) fn group(self) -> &'static str {
        let (en, fr) = self.is().map_or(PROPERTIES, |spec| spec.group);
        tr(en, fr)
    }

    pub(super) fn name(self) -> &'static str {
        self.is().map_or_else(PropertyKey::shown, |spec| tr(spec.name.0, spec.name.1))
    }

    pub(super) fn line(self) -> Option<&'static str> {
        self.is().ok().map(|spec| tr(spec.line.0, spec.line.1)).filter(|line| !line.is_empty())
    }

    pub(super) fn kind(self) -> Kind {
        self.is().map_or(Kind::Text, |spec| spec.kind)
    }

    pub(super) fn get(self, settings: &Settings) -> String {
        self.is().map_or_else(|field| settings.prop(field).to_string(), |spec| (spec.get)(settings))
    }

    fn set(self, settings: &mut Settings, value: &str) {
        match self.is() {
            Ok(spec) => (spec.set)(settings, value),
            Err(field) => settings.property_names.set(field, value.trim()),
        }
    }

    pub(super) fn check(self, value: &str) -> Result<(), String> {
        match self.is() {
            Ok(spec) => (spec.check)(value),
            Err(_) if value.trim().is_empty() => {
                Err(tr("Give the name of a property.", "Donnez le nom d'une propriété.").into())
            }
            Err(_) => Ok(()),
        }
    }

    fn automations() -> LibraryRow {
        LibraryRow::at(0)
    }
}

/// Why the app does nothing by itself beside the plugin.
fn beside_plugin() -> &'static str {
    tr(
        "The Stacks plugin is installed in this vault. Turn off its automatic processing in Obsidian first: both would act on the same files.",
        "Le greffon Stacks est installé dans ce coffre. Désactivez d'abord son traitement automatique dans Obsidian : les deux agiraient sur les mêmes fichiers.",
    )
}

impl Shell {
    /// What the row shows; `None` while the library is not open.
    pub(super) fn library_value(&self, row: LibraryRow) -> Option<String> {
        let shelf = self.library.shelf.as_ref()?;
        let saving = self.library.saving.iter().rev().find(|(of, _)| *of == row);
        Some(saving.map_or_else(|| row.get(&shelf.library.settings()), |(_, value)| value.clone()))
    }

    /// What is said under a row, beside what it always says: why it has no effect.
    pub(super) fn library_note(&self, row: LibraryRow) -> Option<String> {
        let shelf = self.library.shelf.as_ref()?;
        let alone = LibraryRow::automations();
        if row == alone {
            return self.library.plugin.then(|| beside_plugin().to_string());
        }
        if matches!(row.kind(), Kind::Automatic) && self.library_value(alone).as_deref() != Some("on") {
            let off = tr("Off as long as this one is:", "Désactivé tant que celui-ci l'est :");
            return Some(format!("{off} {}", logic::lang::quoted(alone.name())));
        }
        let inbox = row.key() == "inbox-folder" && !row.get(&shelf.library.settings()).trim().is_empty();
        (inbox && shelf.library.inbox_folder().is_none()).then(|| {
            let off = "This folder holds the library, or is the vault itself: nothing is filed from it.";
            tr(off, "Ce dossier contient la bibliothèque, ou est le coffre lui-même : rien n'en est rangé.").to_string()
        })
    }

    /// The settings page, on this setting of the library.
    pub(super) fn show_library_setting(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(Some(settings_page::Section::Library), window, cx);
        self.pick_setting(LibraryRow::named(key).map(settings_page::Row::Library));
        cx.notify();
    }

    /// The next choice or the one before, or a switch on or off. False when the row has no choices.
    pub(super) fn library_shift(
        &mut self,
        row: LibraryRow,
        by: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(now) = self.library_value(row) else { return false };
        let next = match row.kind() {
            Kind::Switch | Kind::Automatic => if by > 0 { "on" } else { "off" }.to_string(),
            Kind::Choice(_) => {
                let choices = self.library_choices(row, &now);
                let at = choices.iter().position(|(value, _)| *value == now).unwrap_or(0) as isize;
                choices[(at + by).clamp(0, choices.len() as isize - 1) as usize].0.clone()
            }
            _ => return false,
        };
        self.set_library(row, next, window, cx);
        true
    }

    /// Enter or a click: the other side of a switch, the next choice, or the text is typed in place.
    pub(super) fn library_press(&mut self, row: LibraryRow, window: &mut Window, cx: &mut Context<Self>) {
        if self.shelf_or_say(cx).is_none() {
            return;
        }
        let Some(now) = self.library_value(row) else { return };
        match row.kind() {
            Kind::Switch | Kind::Automatic => {
                let next = if now == "on" { "off" } else { "on" };
                self.set_library(row, next.into(), window, cx);
            }
            Kind::Choice(_) => {
                let choices = self.library_choices(row, &now);
                let at = choices.iter().position(|(value, _)| *value == now).map_or(0, |at| (at + 1) % choices.len());
                self.set_library(row, choices[at].0.clone(), window, cx);
            }
            Kind::Text | Kind::Lines | Kind::Folder => self.edit_setting(row, &now, window, cx),
        }
    }

    /// The choices of a row; a value of the file that is not among them is one.
    pub(super) fn library_choices(&self, row: LibraryRow, now: &str) -> Vec<(String, String)> {
        let (Kind::Choice(choices), Some(shelf)) = (row.kind(), &self.library.shelf) else { return Vec::new() };
        let mut choices = choices(&shelf.library.settings());
        if !choices.iter().any(|(value, _)| value == now) {
            choices.insert(0, (now.into(), now.into()));
        }
        choices
    }

    /// Writes a setting. What the app does by itself is asked once more beside the plugin.
    pub(super) fn set_library(&mut self, row: LibraryRow, value: String, window: &mut Window, cx: &mut Context<Self>) {
        // Its row says why it is off.
        let held = matches!(row.kind(), Kind::Automatic) && self.library_note(row).is_some();
        if held || self.library_value(row).as_ref() == Some(&value) {
            return cx.notify();
        }
        if row == LibraryRow::automations() && value == "on" && self.library.plugin {
            let act = move |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                this.close_dialog(window, cx);
                this.save_library(row, "on".into(), cx);
            };
            let done = tr("It is off in Obsidian: turn on", "C'est fait dans Obsidian : activer");
            self.question(row.name(), &[beside_plugin()], done, act, window, cx);
            return;
        }
        self.save_library(row, value, cx);
    }

    fn save_library(&mut self, row: LibraryRow, value: String, cx: &mut Context<Self>) {
        self.library.saving.push((row, value));
        if self.library.saving.len() == 1 {
            self.save_next(cx);
        }
        cx.notify();
    }

    /// One after the other, in the order they were asked.
    fn save_next(&mut self, cx: &mut Context<Self>) {
        let (Some(shelf), Some((row, value))) = (self.library.shelf.clone(), self.library.saving.first().cloned())
        else {
            return;
        };
        let write = change(shelf.clone(), move |settings| row.set(settings, &value));
        cx.spawn(async move |this, cx| {
            let written = cx.background_executor().spawn(write).await;
            this.update(cx, |this, cx| {
                if !this.is_library(&shelf) {
                    return;
                }
                let (row, value) = this.library.saving.remove(0);
                this.library.auto.wake();
                if written.is_ok() && row.key() == "pre-extraction-command" {
                    // Typed here: the user knows it.
                    this.allow_command(&value, cx);
                }
                if let Err(why) = written {
                    let what = tr("The setting was not changed:", "Le réglage n'a pas été changé :");
                    this.say(Tone::Failed, format!("{what} {why}"), cx);
                }
                this.save_next(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// « Read again »: the folder and the properties of the library's list become those of the settings.
    pub(super) fn read_library_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let Some(path) = ::library::settings::setting_path(&shelf.library.settings().library_base) else {
            return self.show_library(window, cx);
        };
        let lines = [tr(
            "The references folder and the property of each field are taken from the list. No note is changed.",
            "Le dossier des références et la propriété de chaque champ sont pris de la liste. Aucune note n'est modifiée.",
        )];
        let read = move |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            let Some(shelf) = this.library.shelf.clone() else { return };
            let path = path.clone();
            this.answer_step(Step::Running(tr("Reading the list", "Lecture de la liste").into()), cx);
            let adopt = |shelf: Arc<Shelf>| async move {
                let turn = shelf.library.exclusive().await?;
                let fields = ::library::bases::read_library_base(&turn, &path)?;
                turn.change_settings(|settings| settings.adopt_base(path.as_str(), Some(&fields), false))
            };
            let done =
                |this: &mut Shell, done: Result<(), LibraryError>, window: &mut Window, cx: &mut Context<Shell>| {
                    match done {
                        Ok(()) => this.close_dialog(window, cx),
                        Err(why) => this.answer_step(Step::Failed(why.to_string()), cx),
                    }
                };
            this.ask_library(&shelf, window, cx, move |shelf| Box::pin(adopt(shelf)), done).detach();
        };
        let title = tr("Read the library's list again", "Relire la liste de la bibliothèque");
        self.question(title, &lines, tr("Read it", "Relire"), read, window, cx);
    }

    /// The library's list was renamed here: the settings follow.
    pub(super) fn library_list_moved(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let Some(shelf) = self.library.shelf.clone().filter(|_| self.library_list().as_deref() == Some(from)) else {
            return;
        };
        let vault = shelf.index().vault();
        let (Some(from), Some(to)) = (vault.relative(from), vault.relative(to)) else { return };
        cx.background_executor()
            .spawn(async move {
                // Refused, the Library row offers to make a list: nothing is lost.
                let follow = move |settings: &mut Settings| {
                    settings.follow_rename(&from, &to);
                };
                change(shelf, follow).await.ok();
            })
            .detach();
    }
}

async fn change(shelf: Arc<Shelf>, edit: impl FnMut(&mut Settings) + Send) -> Result<(), LibraryError> {
    shelf.library.exclusive().await?.change_settings(edit)
}
