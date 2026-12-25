//! The files references are attached to, found again: what could be repaired, chosen, then done.

use ::library::{
    health::AttachmentRepair,
    library::Kept,
    maintenance::{apply_repair, check, describe_repair},
    properties::PropertyKey,
    traits::LibraryError,
};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{choose::Change, dialog::Step, report::Report};
use library_jobs::Finished;

/// The repairs of all the references, or of one.
fn repairs(shelf: &Shelf, note: Option<&VaultPath>) -> Result<Vec<AttachmentRepair>, LibraryError> {
    let mut found = check(&shelf.library)?.repairs;
    found.retain(|repair| note.is_none_or(|note| repair.note == *note));
    Ok(found)
}

/// What the repairs did: how many, and those that were not done.
type Repaired = (usize, Vec<String>, Kept);

async fn repair_all(
    shelf: Arc<Shelf>,
    repairs: Vec<AttachmentRepair>,
    ticker: library_jobs::Ticker,
) -> Result<Repaired, LibraryError> {
    let series = shelf.series();
    let (mut done, mut left) = (0, Vec::new());
    for (at, repair) in repairs.iter().enumerate() {
        if ticker.stopped() {
            left.extend(
                repairs[at..].iter().map(|r| format!("{} : {}", r.note.stem(), tr("not reached", "non traitée"))),
            );
            break;
        }
        ticker.at(at, repairs.len());
        match apply_repair(&series.library.exclusive().await?, repair) {
            Ok(true) => done += 1,
            Ok(false) => {
                let why = tr("it changed since the check", "elle a changé depuis la vérification");
                left.push(logic::lang::colon(repair.note.stem(), why));
            }
            Err(why) => left.push(logic::lang::colon(repair.note.stem(), why)),
        }
    }
    Ok((done, left, series.kept.clone()))
}

impl Shell {
    /// The attachments that lead nowhere and the files that could be theirs: of `note`, or of all the references.
    pub(super) fn repair_links(&mut self, note: Option<VaultPath>, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let title = tr("Repair attachment links", "Réparer les liens vers les pièces jointes");
        let step = Step::Loading(tr("Checking the attachments", "Vérification des pièces jointes").into());
        let found: Arc<std::sync::OnceLock<Vec<AttachmentRepair>>> = Arc::default();
        let view = self.show_choices(title.into(), tr("Repair", "Réparer"), step, window, cx, {
            let found = found.clone();
            move |this, chosen, window, cx| {
                let repairs = found.get().map(Vec::as_slice).unwrap_or_default();
                let repairs = chosen.iter().filter_map(|&at| repairs.get(at).cloned()).collect();
                this.apply_repairs(repairs, window, cx);
            }
        });
        let (asked, settings) = (view.downgrade(), shelf.library.settings());
        let search = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(async move { repairs(&shelf, note.as_ref()) }),
            move |_, repairs, _, cx| {
                asked
                    .update(cx, |view, cx| match repairs {
                        Ok(repairs) => {
                            let about = match repairs.is_empty() {
                                true => tr("There is nothing to repair.", "Il n'y a rien à réparer."),
                                false => tr(
                                    "Only the properties of these notes change. No file is moved.",
                                    "Seules les propriétés de ces notes changent. Aucun fichier n'est déplacé.",
                                ),
                            };
                            let attachments = settings.prop(PropertyKey::Attachments);
                            let rows = repairs.iter().map(|repair| Change {
                                name: repair.note.stem().into(),
                                was: None,
                                now: describe_repair(repair, attachments, &settings.legacy_pdf_property),
                                on: true,
                            });
                            view.offer(about, rows.collect(), cx);
                            found.set(repairs).ok();
                        }
                        Err(why) => view.step = Step::Failed(why.to_string()),
                    })
                    .ok();
            },
        );
        view.update(cx, |view, _| view.asking = Some(search));
    }

    fn apply_repairs(&mut self, repairs: Vec<AttachmentRepair>, window: &mut Window, cx: &mut Context<Self>) {
        let notes: Vec<VaultPath> = repairs.iter().map(|repair| repair.note.clone()).collect();
        if !self.ready_for_library(Some(&notes), cx) {
            return;
        }
        let label = tr("Repairing the attachments", "Réparation des pièces jointes");
        self.start_job(
            label,
            window,
            cx,
            move |shelf, ticker| Box::pin(repair_all(shelf, repairs, ticker)),
            move |this, done: Result<Repaired, _>, window, cx| {
                let (count, left, kept) = match done {
                    Ok(done) => done,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                let what = logic::lang::plural(
                    count,
                    ("repair done", "réparation faite"),
                    ("repairs done", "réparations faites"),
                );
                let line = format!("{} {what}", logic::lang::number(count));
                let tone = if left.is_empty() { Tone::Done } else { Tone::Info };
                if !left.is_empty() {
                    let sections = vec![(tr("Not repaired", "Non réparées").to_string(), left)];
                    this.show_report(Report { title: label.into(), line: line.clone(), sections }, window, cx);
                }
                Some(Finished::undoable(tone, line, kept))
            },
        );
    }
}
