//! The bibliography file of the vault, for Pandoc, Quarto or LaTeX: written when it is asked for, and by itself some
//! time after the sources changed when the settings say so (`library_watch.rs`).

use ::library::{
    citations::library_sources,
    export::{ExportResult, Outcome, export},
    settings::Settings,
    traits::LibraryError,
};
use host::Shelf;
use logic::lang::{colon, number, plural, quoted};

use super::*;
use crate::views::library::report::Report;
use library_jobs::Finished;

/// Reads the library and writes the file of the settings; `over` one that is not the app's own too.
pub(super) async fn write_out(shelf: &Shelf, over: bool) -> Result<ExportResult, LibraryError> {
    let library = &shelf.library;
    let done = export(library.vault(), &library.settings(), &library_sources(library)?, over)?;
    if done.outcome != Outcome::Foreign && library.settings().app.exported != done.sha256 {
        // The file is written: if this is not kept, the next export asks, and nothing is lost.
        let kept = |settings: &mut Settings| settings.app.exported.clone_from(&done.sha256);
        library.exclusive().await?.change_settings(kept).ok();
    }
    Ok(done)
}

/// Why a file was left alone.
fn foreign(done: &ExportResult) -> String {
    let what = tr("was changed or made by another program", "a été modifié ou créé par un autre programme");
    format!("{} {what}", done.path)
}

/// The bibliography stays as it is, and why.
pub(super) fn not_exported(done: &ExportResult) -> String {
    colon(tr("Bibliography not exported", "Bibliographie non exportée"), foreign(done))
}

/// `214 references written to library.json (CSL-JSON)`, and what the filter left out.
fn line(done: &ExportResult, filter: &str) -> String {
    let count = done.bibliography.items.len();
    let what = plural(count, ("reference", "référence"), ("references", "références"));
    let there = if done.outcome == Outcome::Written {
        plural(count, ("written to", "écrite dans"), ("written to", "écrites dans"))
    } else {
        tr("already up to date in", "déjà à jour dans")
    };
    let mut line = format!("{} {what} {there} {} ({})", number(count), done.path, done.format.label());
    if done.bibliography.filtered > 0 {
        let out = tr("left out by the filter", "laissées de côté par le filtre");
        line += &format!(" · {} {out} {}", number(done.bibliography.filtered), quoted(filter.trim()));
    }
    line
}

impl Shell {
    pub(super) fn export_bibliography(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_to_file(false, window, cx);
    }

    /// Asks before a file the app did not write goes: it has no undo.
    fn ask_to_replace(&mut self, done: &ExportResult, window: &mut Window, cx: &mut Context<Self>) {
        let title = format!("{} {}{}", tr("Replace", "Remplacer"), done.path.name(), tr("?", " ?"));
        let setting = tr(
            "The bibliography takes its place, and what it holds is lost. To keep it, cancel, and give the bibliography another file in the library's settings.",
            "La bibliographie prend sa place, et ce qu'il contient est perdu. Pour le garder, annulez, et donnez un autre fichier à la bibliographie dans les réglages de la bibliothèque.",
        );
        let act = |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            this.close_dialog(window, cx);
            this.export_to_file(true, window, cx);
        };
        let why = format!("{}.", foreign(done));
        self.question(&title, &[&why, setting], tr("Replace", "Remplacer"), act, window, cx);
    }

    fn export_to_file(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let filter = shelf.library.settings().export_filter.clone();
        self.start_whole_job(
            tr("Exporting the bibliography", "Export de la bibliographie"),
            window,
            cx,
            move |shelf| Box::pin(async move { write_out(&shelf, over).await }),
            move |this, done, window, cx| {
                let done = match done {
                    Ok(done) => done,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                if done.outcome == Outcome::Foreign {
                    match this.dialog.is_some() {
                        // Another dialog was opened meanwhile, and what is typed there has no undo: the question
                        // waits behind a button.
                        true => this.say_offering(Tone::Failed, not_exported(&done), Offer::ExportOver, cx),
                        false => this.ask_to_replace(&done, window, cx),
                    }
                    return None;
                }
                let line = line(&done, &filter);
                let problems = &done.bibliography.problems;
                if !problems.is_empty() && this.dialog.is_none() {
                    let named = |problem: &::library::bibliography::BibProblem| {
                        let name = problem.citekey.clone().unwrap_or_else(|| problem.path.to_string());
                        colon(name, &problem.problem)
                    };
                    let sections = vec![(tr("To check", "À vérifier").into(), problems.iter().map(named).collect())];
                    let title = tr("Bibliography exported", "Bibliographie exportée").into();
                    this.show_report(Report { title, line: line.clone(), sections }, window, cx);
                }
                Some(Finished::said(Tone::Done, line))
            },
        );
    }
}
