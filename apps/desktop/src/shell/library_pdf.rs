//! The PDF of a source: finding one, and the highlights that are in it. And completing the source itself.

use ::library::{
    extract::{describe_extraction, notes_for},
    metadata::fulltext::PdfCandidate,
    traits::LibraryError,
};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{
    dialog::Step,
    find_pdf::{FindPdf, FindPdfEvent},
    report::Report,
};
use library_jobs::Finished;

/// The highlights of a PDF another program saved, in each note that has it. Only what changed is told.
pub(super) async fn extract_saved(shelf: &Shelf, pdf: &VaultPath) -> Vec<(Tone, String, Option<Offer>)> {
    let mut said = Vec::new();
    // Written by the library itself: its highlights are in the note.
    if shelf.is_ours(pdf) {
        return said;
    }
    let allowed = library_command::is_allowed(&shelf.library.settings().pre_extraction_command);
    for note in notes_for(&shelf.library, pdf).unwrap_or_default() {
        // One PDF of several sources goes through the command once.
        match shelf.extract_asked(&note, allowed && !shelf.is_ours(pdf)).await {
            Ok(done) => {
                said.extend(done.trouble.map(|why| (Tone::Failed, why, None)));
                if done.summary.changed {
                    said.push((Tone::Done, describe_extraction(&done.summary), None));
                }
            }
            Err(why) => said.push((Tone::Failed, logic::lang::colon(note.stem(), why), None)),
        }
    }
    said
}

impl Shell {
    /// The source shown, or a message that asks for one.
    pub(super) fn source_or_say(&mut self, cx: &mut Context<Self>) -> Option<VaultPath> {
        self.shelf_or_say(cx)?;
        let source = self.source_here();
        if source.is_none() {
            let first = tr("Open a reference note first", "Ouvrez d'abord une note de référence");
            self.say(Tone::Info, first, cx);
        }
        source
    }

    /// Looks the open note up by its identifier, fills it and names it. A note outside the references may be one the
    /// Kindle plugin wrote: the library says what is missing.
    pub(super) fn complete_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let path = self.pane().path.clone().filter(|_| self.pane().shows_note());
        let Some(note) = path.and_then(|path| shelf.index().vault().relative(&path)) else {
            self.source_or_say(cx);
            return;
        };
        if !self.ready_for_library(Some(std::slice::from_ref(&note)), cx) {
            return;
        }
        self.start_whole_job(
            tr("Completing the source", "Recherche de la source"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let series = shelf.series();
                    let done = series.complete_asked(&note).await?;
                    let said = done.message(&shelf.library.settings()).unwrap_or_default();
                    let tone = if done.into_changed().is_ok() { Tone::Done } else { Tone::Info };
                    Ok((tone, said, series.kept.clone()))
                })
            },
            |_, done, _, _| match done {
                Ok((tone, said, kept)) => Some(Finished::undoable(tone, said, kept)),
                Err(LibraryError::Cancelled) => None,
                Err(why) => Some(Finished::said(Tone::Failed, why.to_string())),
            },
        );
    }

    /// The highlights of the PDF of the source shown.
    pub(super) fn extract_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.source_or_say(cx) {
            self.extract_notes(vec![note], window, cx);
        }
    }

    pub(super) fn extract_notes(&mut self, notes: Vec<VaultPath>, window: &mut Window, cx: &mut Context<Self>) {
        self.with_command(window, cx, move |this, window, cx| this.extract_now(notes.clone(), window, cx));
    }

    fn extract_now(&mut self, notes: Vec<VaultPath>, window: &mut Window, cx: &mut Context<Self>) {
        if notes.is_empty() || !self.ready_for_library(Some(&notes), cx) {
            return;
        }
        let total = notes.len();
        self.start_job(
            tr("Taking the highlights", "Lecture des surlignages"),
            window,
            cx,
            move |shelf, ticker| {
                Box::pin(async move {
                    let (mut said, mut failed) = (Vec::new(), Vec::new());
                    for (at, note) in notes.into_iter().enumerate() {
                        if ticker.stopped() {
                            break;
                        }
                        ticker.at(at, total);
                        match shelf.extract_asked(&note, true).await {
                            Ok(done) => {
                                failed.extend(done.trouble.map(|why| logic::lang::colon(note.stem(), why)));
                                said.push(describe_extraction(&done.summary));
                            }
                            Err(why) => failed.push(logic::lang::colon(note.stem(), why)),
                        }
                    }
                    Ok((said, failed))
                })
            },
            move |this, done: Result<(Vec<String>, Vec<String>), LibraryError>, window, cx| {
                let (said, failed) = match done {
                    Ok(done) => done,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                let tone = match (said.len(), failed.is_empty()) {
                    (0, false) => Tone::Failed,
                    (read, true) if read == total => Tone::Done,
                    _ => Tone::Info,
                };
                if total == 1 {
                    // What was read, and what went wrong with it, are one message.
                    let all: Vec<_> = said.into_iter().chain(failed).collect();
                    return (!all.is_empty()).then(|| Finished::said(tone, all.join(" · ")));
                }
                let number = logic::lang::number;
                let read =
                    logic::lang::plural(said.len(), ("PDF read of", "PDF lu sur"), ("PDFs read of", "PDF lus sur"));
                let line = format!("{} {read} {}", number(said.len()), number(total));
                if !failed.is_empty() {
                    let title = tr("Highlights", "Surlignages").to_string();
                    let sections = vec![(tr("Not read", "Non lus").to_string(), failed)];
                    this.show_report(Report { title, line: line.clone(), sections }, window, cx);
                }
                Some(Finished::said(tone, line))
            },
        );
    }

    /// Has Parabloom expand the highlights of the PDF of the source shown to whole paragraphs, in the PDF and in the
    /// note. « Undo » gives both back.
    pub(super) fn expand_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.source_or_say(cx) else { return };
        if !self.ready_for_library(Some(std::slice::from_ref(&note)), cx) {
            return;
        }
        self.start_whole_job(
            tr("Expanding the highlights", "Extension des surlignages"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let series = shelf.series();
                    let done = shelf.expand_highlights(&note, &series).await;
                    // Whatever came after, a PDF that was written over can be given back.
                    Ok((done, series.kept.clone()))
                })
            },
            |_, done, _, _| match done {
                Ok((Ok(done), kept)) => {
                    let read = describe_extraction(&done.summary);
                    let (tone, said) = match done.trouble {
                        Some(why) => (Tone::Failed, format!("{why} · {read}")),
                        None if done.summary.count == 0 => (Tone::Info, read),
                        None => (Tone::Done, read),
                    };
                    Some(Finished::undoable(tone, said, kept))
                }
                Ok((Err(why), kept)) => Some(Finished::undoable(Tone::Failed, why.to_string(), kept)),
                Err(LibraryError::Cancelled) => None,
                Err(why) => Some(Finished::said(Tone::Failed, why.to_string())),
            },
        );
    }

    /// Looks for an open copy of the PDF of the source shown, for the user to choose.
    pub(super) fn find_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.source_or_say(cx) {
            self.find_pdf_of(note, window, cx);
        }
    }

    pub(super) fn find_pdf_of(&mut self, note: VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready_for_library(Some(std::slice::from_ref(&note)), cx) {
            return;
        }
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let theme = self.theme;
        let view = cx.new(|cx| FindPdf::new(note.stem(), theme, cx));
        cx.subscribe_in(&view, window, |this, view, event, window, cx| match event {
            FindPdfEvent::Save(candidate) => this.save_pdf(view, candidate.clone(), window, cx),
            FindPdfEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
        let asked = view.downgrade();
        let search = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(async move { shelf.full_text.search(&note).await }),
            move |_, offer, _, cx| {
                asked
                    .update(cx, |view, _| match offer {
                        Ok(offer) => (view.offer, view.step) = (Some(offer), Step::Ready),
                        Err(why) => view.step = Step::Failed(why.to_string()),
                    })
                    .ok();
            },
        );
        view.update(cx, |view, _| view.asking = Some(search));
    }

    fn save_pdf(&mut self, view: &Entity<FindPdf>, from: PdfCandidate, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(shelf), Some(offer)) = (self.library.shelf.clone(), view.read(cx).offer.clone()) else { return };
        if !self.ready_for_library(Some(std::slice::from_ref(&offer.note)), cx) {
            return;
        }
        let name = offer.note.stem().to_string();
        view.update(cx, |view, cx| {
            view.step = Step::Running(tr("Downloading the PDF", "Téléchargement du PDF").into());
            cx.notify();
        });
        let own = view.entity_id();
        self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(async move { shelf.full_text.save(&offer, &from).await }),
            move |this, saved, window, cx| {
                let open = this.dialog_of::<FindPdf>().filter(|_| this.shows_dialog(own));
                match saved {
                    Ok(pdf) => {
                        if open.is_some() {
                            this.close_dialog(window, cx);
                        }
                        this.follow_library_moves(cx);
                        let said = tr("attached to", "joint à");
                        this.say(Tone::Done, format!("{} {said} {name}", pdf.name()), cx);
                    }
                    Err(why) => match open {
                        Some(view) => view.update(cx, |view, _| view.step = Step::Failed(why.to_string())),
                        None => this.say(Tone::Failed, why.to_string(), cx),
                    },
                }
            },
        )
        .detach();
    }
}
