//! Importing references from Zotero or from a bibliography file, of the vault or not: the dialog, the preview, the job.

use ::library::{
    file_import,
    importers::{
        detect::IMPORT_EXTENSIONS,
        plan::{ImportPlan, parse_tag_rules},
    },
    settings::{ImportChoices, Settings},
    traits::LibraryError,
    zotero_import::{self, Imported},
};
use host::Shelf;
use logic::lang::{number, plural};

use super::*;
use crate::views::library::{
    dialog::Step,
    import::{Import, ImportEvent},
    report::Report,
};
use library_jobs::Finished;

fn choices_of(settings: &mut Settings, zotero: bool) -> &mut ImportChoices {
    if zotero { &mut settings.zotero_import } else { &mut settings.bibliography_import }
}

/// The files that may hold references, the last changed first.
fn files_of(shelf: &Shelf, zotero: bool) -> Vec<String> {
    let kinds = if zotero { &["json"] } else { IMPORT_EXTENSIONS };
    let mut files = shelf.index().read(|index| index.files());
    files.retain(|file| kinds.contains(&file.path.extension().to_lowercase().as_str()));
    files.sort_by_key(|file| std::cmp::Reverse(file.mtime_ns));
    files.into_iter().map(|file| file.path.to_string()).collect()
}

/// Reads the file, the one that is `outside` the vault if there is one, and keeps the choices for the next time.
async fn plan(
    shelf: Arc<Shelf>,
    choices: ImportChoices,
    outside: Option<PathBuf>,
    zotero: bool,
) -> Result<Arc<ImportPlan>, LibraryError> {
    let (_, wrong) = parse_tag_rules(&choices.tag_rules);
    if !wrong.is_empty() {
        return Err(LibraryError::Invalid(wrong.join("\n")));
    }
    let library = &shelf.library;
    let preview = match &outside {
        Some(file) => shelf.plan_outside(file, &choices, zotero)?,
        None if zotero => zotero_import::plan(library, &choices)?,
        None => file_import::plan(library, &choices)?,
    };
    library.exclusive().await?.change_settings(|settings| {
        let kept = choices_of(settings, zotero);
        // The settings go with the vault: the file they name is one of its own.
        let export_path = if outside.is_some() { &kept.export_path } else { &choices.export_path }.clone();
        *kept = ImportChoices { export_path, ..choices.clone() };
    })?;
    Ok(Arc::new(preview.plan))
}

impl Shell {
    pub(super) fn import_sources(&mut self, zotero: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let mut settings = Settings::clone(&shelf.library.settings());
        let choices = std::mem::take(choices_of(&mut settings, zotero));
        let theme = self.theme;
        let view = cx.new(|cx| Import::new(zotero, choices, settings.statuses, theme, window, cx));
        cx.subscribe_in(&view, window, move |this, view, event, window, cx| match event {
            ImportEvent::Plan(choices) => this.plan_import(view, ImportChoices::clone(choices), window, cx),
            ImportEvent::Import(plan, choices) => {
                this.close_dialog(window, cx);
                this.run_import(plan.clone(), ImportChoices::clone(choices), window, cx);
            }
            ImportEvent::Other => {
                let chosen = view.read(cx).outside().map(Path::to_path_buf);
                this.import_sources(!zotero, window, cx);
                // It may be here because the file is of the other kind.
                if let (Some(file), Some(view)) = (chosen, this.dialog_of::<Import>()) {
                    view.update(cx, |view, cx| view.choose_outside(file, cx));
                }
            }
            ImportEvent::Choose => this.choose_import(view, window, cx),
            ImportEvent::ShowVault => {
                if let Some(vault) = &this.vault {
                    cx.reveal_path(vault);
                }
            }
            ImportEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
        self.reread_import(cx);
    }

    /// The import, if it is shown, lists the files of the vault again: one may have just been saved there.
    pub(super) fn reread_import(&mut self, cx: &mut Context<Self>) {
        let (Some(shelf), Some(view)) = (self.library.shelf.clone(), self.dialog_of::<Import>()) else { return };
        let (view, zotero) = (view.downgrade(), view.read(cx).zotero);
        cx.spawn(async move |_, cx| {
            let files = cx.background_executor().spawn(async move { files_of(&shelf, zotero) }).await;
            view.update(cx, |view, cx| view.offer(files, cx)).ok();
        })
        .detach();
    }

    /// The system's own dialog. A file of the vault chosen there is named as if it was typed.
    fn choose_import(&mut self, view: &Entity<Import>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Choose", "Choisir").into()),
        });
        let view = view.downgrade();
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(file) = paths.into_iter().next()
            {
                view.update(cx, |view, cx| match shelf.index().vault().relative(&file) {
                    Some(inside) => view.choose(inside.as_str(), cx),
                    None => view.choose_outside(file, cx),
                })
                .ok();
            }
        })
        .detach();
    }

    fn plan_import(
        &mut self,
        view: &Entity<Import>,
        choices: ImportChoices,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The plan is made with the notes as they are on disk.
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let (asked, zotero) = (view.downgrade(), view.read(cx).zotero);
        let outside = view.read(cx).outside().map(Path::to_path_buf);
        let task = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(plan(shelf, choices, outside, zotero)),
            move |_, planned, window, cx| {
                asked.update(cx, |view, cx| view.answer(planned.map_err(|why| why.to_string()), window, cx)).ok();
            },
        );
        view.update(cx, |view, cx| {
            view.step = Step::Loading(tr("Reading the file", "Lecture du fichier").into());
            view.asking = Some(task);
            cx.notify();
        });
    }

    pub(super) fn run_import(
        &mut self,
        plan: Arc<ImportPlan>,
        choices: ImportChoices,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.ready_for_library(None, cx) {
            return;
        }
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let before = shelf.library.settings().last_import_backup.clone();
        self.start_job(
            tr("Importing", "Import"),
            window,
            cx,
            move |shelf, ticker| {
                Box::pin(async move {
                    let mut progress = |done, total| ticker.at(done, total);
                    shelf.import(&plan, &choices, &mut progress, &|| ticker.stopped()).await
                })
            },
            move |this, done, window, cx| match done {
                Ok(done) => {
                    this.forget_import();
                    Some(this.imported(done, window, cx))
                }
                // Stopped before its turn: nothing was written.
                Err(LibraryError::Cancelled) if shelf.library.settings().last_import_backup == before => None,
                Err(why) => {
                    let mut said = Finished::said(Tone::Failed, why.to_string());
                    // Once its backup is there, some notes may be written: it can be undone.
                    let began = shelf.library.settings().last_import_backup != before;
                    if began {
                        this.forget_import();
                        said.undo = Some(Undo::Import);
                    }
                    Some(said)
                }
            },
        );
    }

    fn imported(&mut self, done: Imported, window: &mut Window, cx: &mut Context<Self>) -> Finished {
        let written = done.backup.modified.len();
        let created = done.backup.created.len();
        let notes = |n, en, fr| format!("{} {}", number(n), plural(n, en, fr));
        let mut said = format!(
            "{} {}, {}",
            tr("Imported:", "Import terminé :"),
            notes(written, ("note completed", "note complétée"), ("notes completed", "notes complétées")),
            notes(created, ("created", "créée"), ("created", "créées")),
        );
        if let Some(stopped) = done.backup.stopped {
            let (what, of) = (tr("Import stopped after", "Import arrêté après"), tr("of", "sur"));
            said = format!("{what} {} {of} {}", number(stopped.done), number(stopped.total));
        }
        if !done.left.is_empty() {
            let left = done.left.iter().map(|left| logic::lang::colon(&left.note, &left.why)).collect();
            let title = tr("Left as they are", "Laissées telles quelles").to_string();
            let line = said.clone();
            said += &format!(
                " · {}",
                notes(
                    done.left.len(),
                    ("left as it is", "laissée telle quelle"),
                    ("left as they are", "laissées telles quelles")
                )
            );
            let report = Report { title: tr("Import", "Import").into(), line, sections: vec![(title, left)] };
            self.show_report(report, window, cx);
        }
        let tone = if done.left.is_empty() { Tone::Done } else { Tone::Info };
        Finished { undo: Some(Undo::Import), open: Some(done.report), ..Finished::said(tone, said) }
    }

    /// « Undo last import »: asked first, as the message that offered it is long gone.
    pub(super) fn ask_undo_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        if shelf.library.settings().last_import_backup.is_empty() {
            return self.say(Tone::Info, tr("There is no import to undo", "Il n'y a pas d'import à annuler"), cx);
        }
        let lines = [
            tr("The notes it changed get back the text they had.", "Les notes qu'il a changées retrouvent leur texte."),
            tr("The notes it created go to the trash.", "Les notes qu'il a créées vont à la corbeille."),
            tr("A note written in since stays as it is.", "Une note modifiée depuis reste telle quelle."),
        ];
        let act = |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            this.close_dialog(window, cx);
            this.undo_import(window, cx);
        };
        let title = tr("Undo the last import?", "Annuler le dernier import ?");
        self.question(title, &lines, tr("Undo the import", "Annuler l'import"), act, window, cx);
    }
}
