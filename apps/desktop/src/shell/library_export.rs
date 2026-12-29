//! The bibliography file of the vault, for Pandoc, Quarto or LaTeX: written when it is asked for, and by itself some
//! time after the sources changed when the settings say so (`library_watch.rs`).

use ::library::{
    citations::library_sources,
    export::{ExportResult, Found, Outcome, export},
    settings::Settings,
    traits::LibraryError,
};
use host::Shelf;
use logic::lang::{colon, number, plural, quoted};

use super::*;
use crate::views::library::report::Report;
use library_jobs::Finished;

/// Reads the library and writes the file of the settings; over one that is not the app's own, only that of `agreed`.
pub(super) async fn write_out(shelf: &Shelf, agreed: Option<&Found>) -> Result<ExportResult, LibraryError> {
    let library = &shelf.library;
    let done = export(library.vault(), &library.settings(), &library_sources(library)?, agreed)?;
    if done.is_own() && library.settings().app.exported != done.path.as_str() {
        // The file is written: if this is not kept, the next export asks, and nothing is lost.
        let kept = |settings: &mut Settings| settings.app.exported = done.path.to_string();
        library.exclusive().await?.change_settings(kept).ok();
    }
    Ok(done)
}

/// Why a file was left alone. An earlier version may have exported it: only its name and its place are known.
fn foreign(found: &Found) -> String {
    let what = tr("may be the file of another program", "est peut-être le fichier d'un autre programme");
    format!("{} {what}", found.path)
}

/// The bibliography stays as it is, and why.
pub(super) fn not_exported(found: &Found) -> String {
    colon(tr("Bibliography not exported", "Bibliographie non exportée"), foreign(found))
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
        self.export_to_file(None, window, cx);
    }

    /// Asks before a file the app did not write goes: it has no undo.
    fn ask_to_replace(&mut self, found: Found, window: &mut Window, cx: &mut Context<Self>) {
        let title = format!("{} {}{}", tr("Replace", "Remplacer"), found.path.name(), tr("?", " ?"));
        let setting = tr(
            "The bibliography takes its place, now and at each later export, and what it holds is lost. To keep it, cancel, and give the bibliography another file in the library's settings.",
            "La bibliographie prend sa place, maintenant et à chaque export suivant, et ce qu'il contient est perdu. Pour le garder, annulez, et donnez un autre fichier à la bibliographie dans les réglages de la bibliothèque.",
        );
        let why = format!("{}.", foreign(&found));
        let act = move |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            this.close_dialog(window, cx);
            this.export_to_file(Some(found.clone()), window, cx);
        };
        self.question(&title, &[&why, setting], tr("Replace", "Remplacer"), act, window, cx);
    }

    fn export_to_file(&mut self, agreed: Option<Found>, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let filter = shelf.library.settings().export_filter.clone();
        self.start_whole_job(
            tr("Exporting the bibliography", "Export de la bibliographie"),
            window,
            cx,
            move |shelf| Box::pin(async move { write_out(&shelf, agreed.as_ref()).await }),
            move |this, done, window, cx| {
                let done = match done {
                    Ok(done) => done,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                if let Outcome::Foreign(found) = done.outcome {
                    match this.dialog.is_some() {
                        // Another dialog was opened meanwhile, and what is typed there has no undo: the question
                        // waits behind a button.
                        true => this.say_offering(Tone::Failed, not_exported(&found), Offer::ExportOver, cx),
                        false => this.ask_to_replace(found, window, cx),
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
