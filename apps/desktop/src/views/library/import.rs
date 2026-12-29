//! « Import »: a file of references, of the vault or chosen elsewhere, what to do with what it holds (`import_rules.rs`), then what that
//! would do (`import_preview.rs`). Any change of the choices drops the preview: what is imported is what was shown.

use std::{path::PathBuf, sync::Arc};

use ::library::{importers::plan::ImportPlan, settings::ImportChoices};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Task, Window, prelude::*};
use logic::lang::{number, plural, tr};

use super::{
    dialog::{Step, button, frame},
    import_preview,
    lines::{Lines, LinesEvent},
};
use crate::{
    ui::theme::Theme,
    views::{
        field::{Field, FieldEvent},
        palette::{Confirm, ConfirmAside, Dismiss, Next, Prev},
    },
};

/// Files offered under the field.
const OFFERED: usize = 6;

pub enum ImportEvent {
    /// Read the file with these choices, and say what it would do.
    Plan(Box<ImportChoices>),
    Import(Arc<ImportPlan>, Box<ImportChoices>),
    /// The other kind of import: from Zotero, or from a file.
    Other,
    /// Choose a file anywhere on the computer, in the system's own dialog.
    Choose,
    /// Show the folder of the vault, where a file may go.
    ShowVault,
    Cancel,
}

pub struct Import {
    pub(super) card: FocusHandle,
    pub(super) file: Entity<Field>,
    /// A file that is not in the vault, chosen in the system's dialog: it counts in place of the field.
    pub(super) outside: Option<PathBuf>,
    /// The files of the vault that may hold references, the newest first.
    files: Vec<String>,
    /// The vault was looked through, and has none.
    pub(super) none: bool,
    pub(super) at: usize,
    pub(super) rules: Entity<Lines>,
    pub(super) choices: ImportChoices,
    pub(super) statuses: Vec<String>,
    /// The collections of the file, once it was read, and the one whose rule is being chosen.
    pub(super) collections: Vec<String>,
    pub(super) opened: Option<usize>,
    /// Shown in place of the choices.
    planned: Option<Arc<ImportPlan>>,
    /// The file is read for its collections only: the choices stay.
    reading: bool,
    pub zotero: bool,
    pub step: Step,
    /// Reading the file: Escape drops it.
    pub asking: Option<Task<()>>,
    pub(super) theme: Theme,
}

impl EventEmitter<ImportEvent> for Import {}

impl Focusable for Import {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        if self.planned.is_some() { self.card.clone() } else { self.file.focus_handle(cx) }
    }
}

impl Import {
    pub fn new(
        zotero: bool,
        choices: ImportChoices,
        statuses: Vec<String>,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Import {
        let file = cx.new(|cx| Field::new(&choices.export_path, theme, cx).scrolling().in_form());
        cx.subscribe(&file, |this, _, event, cx| match event {
            FieldEvent::Changed => {
                (this.at, this.outside) = (0, None);
                this.collections.clear();
                this.changed(cx);
            }
            FieldEvent::Done => this.confirm(cx),
            FieldEvent::Cancel => this.cancel(cx),
        })
        .detach();
        let name =
            tr("Tags that become properties, one to a line", "Étiquettes qui deviennent des propriétés, une par ligne");
        let rules = cx.new(|cx| Lines::new(&choices.tag_rules, name, "Own = owned: true", theme, window, cx));
        cx.subscribe(&rules, |this, _, event, cx| match event {
            LinesEvent::Changed => this.changed(cx),
            LinesEvent::Cancel => this.cancel(cx),
        })
        .detach();
        Import {
            card: cx.focus_handle(),
            file,
            outside: None,
            files: Vec::new(),
            none: false,
            at: 0,
            rules,
            choices,
            statuses,
            collections: Vec::new(),
            opened: None,
            planned: None,
            reading: false,
            zotero,
            step: Step::Idle,
            asking: None,
            theme,
        }
    }

    pub fn offer(&mut self, files: Vec<String>, cx: &mut Context<Self>) {
        self.none = files.is_empty();
        self.files = files;
        cx.notify();
    }

    /// What the file would do, or why it cannot be read.
    pub fn answer(&mut self, planned: Result<Arc<ImportPlan>, String>, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = None;
        match planned {
            Ok(planned) => {
                self.collections.clone_from(&planned.report.collections);
                self.step = Step::Idle;
                if !self.reading {
                    self.planned = Some(planned);
                    self.step = Step::Ready;
                    window.focus(&self.card, cx);
                }
            }
            Err(why) => self.step = Step::Failed(why),
        }
        cx.notify();
    }

    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        // An answer to the choices of before does not count.
        (self.asking, self.planned) = (None, None);
        self.step = Step::Idle;
        cx.notify();
    }

    pub(super) fn typed(&self, cx: &gpui::App) -> String {
        self.file.read(cx).text().trim().to_string()
    }

    /// The files that have what is typed in their path; none once it is one of them, or once another is chosen.
    pub(super) fn offered(&self, cx: &gpui::App) -> Vec<&String> {
        if self.outside.is_some() {
            return Vec::new();
        }
        let typed = self.typed(cx).to_lowercase();
        if self.files.iter().any(|file| file.to_lowercase() == typed) {
            return Vec::new();
        }
        self.files.iter().filter(|file| file.to_lowercase().contains(&typed)).take(OFFERED).collect()
    }

    pub fn choose(&mut self, file: &str, cx: &mut Context<Self>) {
        self.file.update(cx, |field, cx| field.set(file, cx));
        self.outside = None;
        self.collections.clear();
        self.changed(cx);
    }

    fn go(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.offered(cx).len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
        cx.notify();
    }

    /// Reads the file: for its collections only, or to say what it would do.
    pub(super) fn read(&mut self, reading: bool, cx: &mut Context<Self>) {
        // By its name alone: the report says it, and the vault goes to other computers.
        let outside = self.outside.as_ref().map(|file| file.file_name().unwrap_or_default().to_string_lossy());
        self.choices.export_path = outside.map_or_else(|| self.typed(cx), |name| name.into_owned());
        self.choices.tag_rules = self.rules.read(cx).text(cx);
        if !self.has_file(cx) {
            self.step = Step::Failed(tr("Choose a file first.", "Choisissez d'abord un fichier.").into());
            return cx.notify();
        }
        self.reading = reading;
        cx.emit(ImportEvent::Plan(Box::new(self.choices.clone())));
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.asking.is_some() {
            return;
        }
        if let Some(planned) = &self.planned {
            if planned.updates.len() + planned.creates.len() > 0 {
                cx.emit(ImportEvent::Import(planned.clone(), Box::new(self.choices.clone())));
            }
            return;
        }
        match self.offered(cx).get(self.at).map(|file| file.to_string()) {
            Some(file) => self.choose(&file, cx),
            None => self.read(false, cx),
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.asking.take().is_some() {
            self.step = Step::Idle;
            return cx.notify();
        }
        cx.emit(ImportEvent::Cancel);
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.changed(cx);
        window.focus(&self.file.focus_handle(cx), cx);
    }
}

impl Render for Import {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let body = match &self.planned {
            Some(planned) => import_preview::page(planned, self.zotero, t),
            None => self.choices_page(window, cx),
        };
        let (main, off) = match &self.planned {
            Some(plan) => {
                let count = plan.updates.len() + plan.creates.len();
                let what = plural(count, ("reference", "référence"), ("references", "références"));
                (format!("{} {} {what}", tr("Import", "Importer"), number(count)), count == 0)
            }
            None => (tr("Preview", "Aperçu").into(), self.asking.is_some() || !self.has_file(cx)),
        };
        let cancel = button("dialog-cancel", tr("Cancel", "Annuler"), false, false, t)
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
        let back = button("import-back", tr("Change the choices", "Changer les choix"), false, false, t)
            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)));
        let confirm = button("dialog-confirm", main, true, off, t).on_click(cx.listener(|this, _, _, cx| {
            // The button says what it does, whatever file the list has in front.
            if this.planned.is_some() { this.confirm(cx) } else { this.read(false, cx) }
        }));
        let mut buttons = vec![cancel.into_any_element()];
        buttons.extend(self.planned.is_some().then(|| back.into_any_element()));
        buttons.push(confirm.into_any_element());
        let title = match self.zotero {
            true => tr("Import from Zotero", "Importer depuis Zotero"),
            false => tr("Import a bibliography file", "Importer un fichier de bibliographie"),
        };
        frame("import", title, body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &ConfirmAside, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.go(1, cx)))
            .on_action(cx.listener(|this, _: &Prev, _, cx| this.go(-1, cx)))
    }
}

/// What tests ask of it.
#[cfg(test)]
impl Import {
    pub fn typed_file(&self, cx: &gpui::App) -> String {
        self.typed(cx)
    }

    pub fn collections_read(&self) -> Vec<String> {
        self.collections.clone()
    }

    pub fn shown(&self) -> (Arc<ImportPlan>, ImportChoices) {
        (self.planned.clone().expect("a preview"), self.choices.clone())
    }

    pub fn rule_lines(&self) -> Entity<Lines> {
        self.rules.clone()
    }
}
