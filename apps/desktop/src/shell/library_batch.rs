//! « Batch edit »: the notes it may act on, the preview of a choice, the job, and what it came to.

use ::library::{
    batch::{Batch as Done, BatchAction, BatchPlan, describe_result, run_batch},
    batch_actions::BatchScope,
    library::Kept,
    traits::LibraryError,
};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{
    batch::{Batch, BatchEvent},
    dialog::Step,
    report::Report,
};
use library_jobs::Finished;

/// What the dialog was opened on.
#[derive(Clone)]
pub(super) enum Aim {
    /// The note in sight, if there is one.
    Here(Option<VaultPath>),
    /// Notes the user selected.
    Notes(Vec<VaultPath>),
    Folder(VaultPath),
}

/// The notes to choose from, the likeliest first. All the references are always there.
fn scopes(shelf: &Shelf, aim: &Aim) -> Result<Vec<BatchScope>, LibraryError> {
    let kindle = |note: &VaultPath| shelf.complete(note);
    let batch = shelf.batch(&kindle);
    let mut out = match aim {
        // One not written yet, or gone since, links to nothing.
        Aim::Here(note) if note.as_ref().is_none_or(|note| !shelf.library.vault().exists(note)) => Vec::new(),
        Aim::Here(None) => Vec::new(),
        Aim::Here(Some(note)) => {
            let mut near = vec![batch.linking_to(note)?, batch.linked_from(note)?];
            if shelf.library.is_reference(note) {
                let label = tr("This reference", "Cette référence").to_string();
                near.insert(0, BatchScope { label, files: vec![note.clone()] });
            }
            near
        }
        Aim::Notes(notes) => {
            let label = tr("Selected", "Sélectionnées").to_string();
            vec![BatchScope { label, files: notes.clone() }]
        }
        Aim::Folder(folder) => vec![batch.in_folder(folder)?],
    };
    out.retain(|scope| !scope.files.is_empty());
    let all = batch.all_references()?;
    // The folder of them all is not said twice.
    if matches!(aim, Aim::Folder(_)) {
        out.retain(|scope| scope.files != all.files);
    }
    out.push(all);
    Ok(out)
}

fn plan(shelf: &Shelf, notes: Vec<VaultPath>, action: &BatchAction) -> BatchPlan<VaultPath> {
    let kindle = |note: &VaultPath| shelf.complete(note);
    shelf.batch(&kindle).plan(notes, action)
}

impl Shell {
    /// The command: on what is selected in the list in sight, or around the note in sight.
    pub(super) fn batch_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.pane().list_view().map(|list| list.read(cx).selected()).unwrap_or_default();
        let aim = match selected.is_empty() {
            true => Aim::Here(self.note_here()),
            false => Aim::Notes(selected),
        };
        self.batch_edit(aim, None, window, cx);
    }

    /// The note in sight, as the library names it.
    fn note_here(&self) -> Option<VaultPath> {
        let shelf = self.library.shelf.as_ref()?;
        let path = self.pane().path.as_ref().filter(|_| self.pane().shows_note())?;
        shelf.index().vault().relative(path)
    }

    /// `status`: the one the notes have, so that the next one is proposed.
    pub(super) fn batch_edit(&mut self, aim: Aim, status: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        // What is typed counts in the preview.
        self.each_pane(|this| this.keep_card(cx));
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let settings = shelf.library.settings();
        // A note that is not a source is the collection of those that link to it.
        let collection = match &aim {
            Aim::Here(Some(note)) if !shelf.library.is_reference(note) => format!("[[{}]]", note.stem()),
            _ => String::new(),
        };
        let theme = self.theme;
        let view = cx.new(|cx| {
            let mut view = Batch::new(settings.statuses.clone(), &collection, theme, cx);
            view.after(status);
            let sends = !settings.tablet_folder.trim().is_empty() && !settings.send_status.trim().is_empty();
            view.sends = sends.then(|| settings.send_status.clone());
            view
        });
        cx.subscribe_in(&view, window, |this, view, event, window, cx| match event {
            BatchEvent::Plan(notes, action) => this.plan_batch(view, notes.clone(), action.clone(), window, cx),
            BatchEvent::Apply(notes, action) => {
                this.close_dialog(window, cx);
                this.run_batch(notes.clone(), action.clone(), window, cx);
            }
            BatchEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        let asked = view.downgrade();
        let look = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(async move { scopes(&shelf, &aim) }),
            move |_, found, _, cx| {
                asked
                    .update(cx, |view, cx| match found {
                        Ok(scopes) => view.offer(scopes, cx),
                        Err(why) => view.step = Step::Failed(why.to_string()),
                    })
                    .ok();
            },
        );
        view.update(cx, |view, _| view.asking = Some(look));
        self.show_dialog(&view, window, cx);
    }

    fn plan_batch(
        &mut self,
        view: &Entity<Batch>,
        notes: Vec<VaultPath>,
        action: BatchAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shelf) = self.library.shelf.clone() else { return };
        let asked = view.downgrade();
        let task = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(async move { Ok(plan(&shelf, notes, &action)) }),
            move |_, planned, _, cx| {
                asked
                    .update(cx, |view, cx| match planned {
                        Ok(plan) => view.planned(plan, cx),
                        Err(why) => view.step = Step::Failed(why.to_string()),
                    })
                    .ok();
            },
        );
        view.update(cx, |view, _| view.asking = Some(task));
    }

    pub(super) fn run_batch(
        &mut self,
        notes: Vec<VaultPath>,
        action: BatchAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One that renames also writes in the notes that link to them.
        let renames = matches!(action, BatchAction::RegenerateCitekey | BatchAction::Complete);
        let written = (!renames).then_some(notes.as_slice());
        if notes.is_empty() || !self.ready_for_library(written, cx) {
            return;
        }
        let label = action.label();
        self.start_job(
            label,
            window,
            cx,
            move |shelf, ticker| {
                Box::pin(async move {
                    let series = shelf.series();
                    let kindle = |note: &VaultPath| series.complete(note);
                    let batch = series.batch(&kindle);
                    let (batch, action) = (&batch, &action);
                    ticker.at(0, notes.len());
                    let work = |note: VaultPath| async move { batch.apply(&note, action).await };
                    let done = run_batch(notes, work, || ticker.stopped(), |done, all, _| ticker.at(done, all)).await;
                    Ok((done, series.kept.clone()))
                })
            },
            move |this, done: Result<(Done<VaultPath>, Kept), _>, window, cx| {
                let (done, kept) = match done {
                    Ok(done) => done,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                let line = logic::lang::colon(label, describe_result(&done));
                if !done.failed.is_empty() {
                    let failed = done.failed.iter().map(|(note, why)| logic::lang::colon(note.stem(), why)).collect();
                    let mut sections = vec![(tr("Failed", "En échec").to_string(), failed)];
                    if !done.not_run.is_empty() {
                        let left = done.not_run.iter().map(|note| note.stem().to_string()).collect();
                        sections.push((tr("Not reached", "Non traitées").to_string(), left));
                    }
                    this.show_report(Report { title: label.into(), line: line.clone(), sections }, window, cx);
                }
                let tone = if done.failed.is_empty() { Tone::Done } else { Tone::Failed };
                Some(Finished::undoable(tone, line, kept))
            },
        );
    }

    /// « Undo » of a batch, a merge, a refresh, a repair or a new citekey.
    pub(super) fn take_back(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready_for_library(None, cx) {
            let still = tr("Save that note, then undo", "Enregistrez cette note, puis annulez");
            return self.say_with(Tone::Info, still, Some(Undo::Library(kept)), cx);
        }
        let label = tr("Undoing", "Annulation");
        // Not begun, it takes nothing: the way back is still whole.
        let (undo, still) = (Undo::Library(kept.clone()), tr("Not undone yet", "Pas encore annulé"));
        let again = undo.clone();
        let began = self.start_whole_job(
            label,
            window,
            cx,
            move |shelf| Box::pin(async move { shelf.take_back(&kept).await }),
            move |this, done, window, cx| {
                let done = match done {
                    Ok(done) => done,
                    Err(LibraryError::Cancelled) => {
                        return Some(Finished { undo: Some(again), ..Finished::said(Tone::Info, still) });
                    }
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                let as_before = tr("as before", "comme avant");
                let count = logic::lang::number(done.restored.len());
                let line = format!("{} {count} {as_before}", tr("Undone:", "Annulé :"));
                if done.left.is_empty() {
                    return Some(Finished::said(Tone::Done, line));
                }
                let left = done.left.iter().map(|(note, why)| logic::lang::colon(note.stem(), why)).collect();
                let sections = vec![(tr("Left as they are", "Laissées telles quelles").to_string(), left)];
                this.show_report(Report { title: label.into(), line: line.clone(), sections }, window, cx);
                Some(Finished::said(Tone::Info, line))
            },
        );
        if !began {
            self.say_with(Tone::Info, still, Some(undo), cx);
        }
    }
}
