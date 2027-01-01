use ::library::{
    bibliography::{build_bibliography, render},
    citations::{Citations, Copied, Kind, scope_of_all, write_bibliography},
    cite::pandoc_key,
    traits::LibraryError,
};
use host::Shelf;
use logic::lang::{number, plural};
use store::VaultPath;

use super::*;
use library_jobs::{Finished, Ticker};

#[derive(Clone, Copy)]
pub(super) enum Form {
    Text,
    Markdown,
}

fn sentence(said: &str) -> String {
    let mut chars = said.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn failed(why: &LibraryError) -> Option<Finished> {
    (!matches!(why, LibraryError::Cancelled)).then(|| Finished::said(Tone::Failed, sentence(&why.to_string())))
}

async fn format(
    shelf: Arc<Shelf>,
    ticker: Ticker,
    citations: Arc<Citations>,
    of: Vec<VaultPath>,
    kind: Kind,
) -> Result<Copied, LibraryError> {
    let library = &shelf.library;
    let copied = citations.format(library.vault(), &library.settings(), &scope_of_all(library, &of)?, kind)?;
    if ticker.stopped() { Err(LibraryError::Cancelled) } else { Ok(copied) }
}

impl Shell {
    fn cited_here(&mut self, cx: &mut Context<Self>) -> Option<VaultPath> {
        let shelf = self.shelf_or_say(cx)?;
        self.flush(cx);
        let pane = self.pane();
        let shown = if pane.shows_note() { pane.path.as_ref() } else { pane.file_path() };
        let here = shown.and_then(|path| shelf.index().vault().relative(path));
        let here = here.filter(|path| path.is_note() || path.extension() == "base");
        if here.is_none() {
            let first = tr("Open a note or a list first", "Ouvrez d'abord une note ou une liste");
            self.say(Tone::Info, first, cx);
        }
        here
    }

    pub(super) fn copy_citation_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.source_or_say(cx) {
            self.copy_formatted(vec![note], Kind::Citation, Form::Text, window, cx);
        }
    }

    pub(super) fn copy_bibliography_here(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(here) = self.cited_here(cx) {
            self.copy_formatted(vec![here], Kind::Bibliography, form, window, cx);
        }
    }

    pub(super) fn copy_formatted(
        &mut self,
        of: Vec<VaultPath>,
        kind: Kind,
        form: Form,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let citations = self.library.citations.clone();
        self.start_job(
            tr("Formatting", "Mise en forme"),
            window,
            cx,
            move |shelf, ticker| Box::pin(format(shelf, ticker, citations, of, kind)),
            move |_, copied: Result<Copied, _>, _, cx| match copied {
                Ok(copied) => {
                    let said = sentence(&copied.message());
                    let text = match form {
                        Form::Text => copied.formatted.text,
                        Form::Markdown => copied.formatted.markdown,
                    };
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    let tone = if copied.missing.is_empty() { Tone::Done } else { Tone::Info };
                    Some(Finished::said(tone, said))
                }
                Err(why) => failed(&why),
            },
        );
    }

    pub(super) fn insert_bibliography(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(here) = self.cited_here(cx) else { return };
        if !here.is_note() || self.source_here().is_some() {
            let first =
                tr("Open the note that cites your sources first", "Ouvrez d'abord la note qui cite vos sources");
            return self.say(Tone::Info, first, cx);
        }
        let Some(path) = self.pane().path.clone() else { return };
        let citations = self.library.citations.clone();
        self.start_job(
            tr("Formatting", "Mise en forme"),
            window,
            cx,
            move |shelf, ticker| Box::pin(format(shelf, ticker, citations, vec![here], Kind::Bibliography)),
            move |this, copied: Result<Copied, _>, _, cx| {
                let copied = match copied {
                    Ok(copied) => copied,
                    Err(why) => return failed(&why),
                };
                let Some(pane) = this.panes.iter().position(|pane| pane.path.as_ref() == Some(&path)) else {
                    let gone =
                        tr("The note was closed: nothing was written", "La note a été fermée : rien n'a été écrit");
                    return Some(Finished::said(Tone::Info, gone));
                };
                this.panes[pane].editor.clone().update(cx, |editor, cx| {
                    let new = write_bibliography(editor.text(), &copied.formatted.markdown);
                    if new != editor.text() {
                        let (at, scroll) = editor.view();
                        editor.rewrite(&new, cx);
                        editor.set_view(at, scroll, cx);
                    }
                });
                let count = copied.items.len();
                let what = plural(count, ("reference", "référence"), ("references", "références"));
                let said = format!(
                    "{} {} {what} ({})",
                    tr("Bibliography written:", "Bibliographie écrite :"),
                    number(count),
                    copied.style
                );
                if copied.missing.is_empty() {
                    return Some(Finished::said(Tone::Done, said));
                }
                let missing = tr("Not in your library:", "Absentes de votre bibliothèque :");
                Some(Finished::said(Tone::Info, format!("{said}. {missing} {}", copied.missing.join("; "))))
            },
        );
    }

    pub(super) fn copy_pandoc(&mut self, cx: &mut Context<Self>) {
        let Some(note) = self.source_or_say(cx) else { return };
        let Some(shelf) = self.library.shelf.clone() else { return };
        let key = shelf.library.citekey_of(&note);
        if key.is_empty() {
            let none = tr("This reference has no citekey yet", "Cette référence n'a pas encore de clé de citation");
            return self.say(Tone::Info, none, cx);
        }
        let cited = format!("[{}]", pandoc_key(&key));
        cx.write_to_clipboard(ClipboardItem::new_string(cited.clone()));
        self.say(Tone::Done, format!("{} {cited}", tr("Copied", "Copié :")), cx);
    }

    pub(super) fn copy_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.source_or_say(cx) else { return };
        let Some(shelf) = self.library.shelf.clone() else { return };
        self.flush(cx);
        let entry = move |shelf: Arc<Shelf>| async move {
            let (settings, sources) = (shelf.library.settings(), scope_of_all(&shelf.library, &[note])?.sources);
            let built = build_bibliography(&sources, &settings.property_names, None);
            if built.items.is_empty() {
                let why = built.problems.first().map(|problem| problem.problem.to_string()).unwrap_or_default();
                return Err(LibraryError::Invalid(format!("{} {why}", tr("Nothing to copy:", "Rien à copier :"))));
            }
            Ok((render(&built.items, settings.export_format), settings.export_format))
        };
        self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(entry(shelf)),
            |this, entry, _, cx| match entry {
                Ok((text, format)) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    this.say(Tone::Done, format!("{} ({})", tr("Entry copied", "Entrée copiée"), format.label()), cx);
                }
                Err(why) => this.say(Tone::Failed, why.to_string(), cx),
            },
        )
        .detach();
    }

    pub(super) fn with_bibliography(&self, files: &[PathBuf]) -> Vec<VaultPath> {
        let Some(shelf) = &self.library.shelf else { return Vec::new() };
        let paths = files.iter().filter_map(|path| shelf.index().vault().relative(path));
        let stands = |path: &VaultPath| match files.len() {
            1 => path.is_note() || path.extension() == "base" || self.dirs.contains(&files[0]) || path.is_root(),
            _ => shelf.library.is_reference(path),
        };
        paths.filter(stands).collect()
    }
}
