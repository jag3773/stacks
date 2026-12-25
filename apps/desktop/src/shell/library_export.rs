//! The bibliography file of the vault, for Pandoc, Quarto or LaTeX: written when it is asked for, and by itself some
//! time after the sources changed when the settings say so (`library_watch.rs`).

use ::library::{
    citations::library_sources,
    export::{ExportResult, export},
    traits::LibraryError,
};
use host::Shelf;
use logic::lang::{colon, number, plural, quoted};

use super::*;
use crate::views::library::report::Report;
use library_jobs::Finished;

/// Reads the library and writes the file of the settings.
pub(super) fn write_out(shelf: &Shelf) -> Result<ExportResult, LibraryError> {
    let library = &shelf.library;
    export(library.vault(), &library.settings(), &library_sources(library)?)
}

/// `214 references written to library.json (CSL-JSON)`, and what the filter left out.
fn line(done: &ExportResult, filter: &str) -> String {
    let count = done.bibliography.items.len();
    let what = plural(count, ("reference", "référence"), ("references", "références"));
    let there = if done.written {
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
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let filter = shelf.library.settings().export_filter.clone();
        self.start_job(
            tr("Exporting the bibliography", "Export de la bibliographie"),
            window,
            cx,
            |shelf, _| Box::pin(async move { write_out(&shelf) }),
            move |this, done, window, cx| {
                let done = match done {
                    Ok(done) => done,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                let line = line(&done, &filter);
                let problems = &done.bibliography.problems;
                if !problems.is_empty() {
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
