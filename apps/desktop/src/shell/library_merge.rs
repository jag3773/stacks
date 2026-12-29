//! Duplicates: the list of them, the two notes side by side, and the merge.

use ::library::{
    duplicates::{DupNote, DuplicateGroup, Ticket, preferred_keeper},
    maintenance::duplicate_groups,
    merge::{MergeOutcome, MergePlan, merge, plan_merge},
    properties::PropertyKey,
    traits::LibraryError,
};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{
    dialog::Step,
    duplicates::{Duplicates, DuplicatesEvent},
    merge::{Merge, MergeEvent},
};
use library_jobs::Finished;

/// The note of the group that is named after its citekey.
fn keeper(shelf: &Shelf, group: &DuplicateGroup) -> Option<VaultPath> {
    let library = &shelf.library;
    let notes = group.paths.iter().map(|path| DupNote { properties: library.properties(path), path: path.clone() });
    preferred_keeper(&notes.collect::<Vec<_>>(), library.settings().prop(PropertyKey::Citekey))
}

impl Shell {
    /// The sources several notes describe.
    pub(super) fn review_duplicates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.list_duplicates(false, window, cx);
    }

    /// `merged`: some were just merged, and a message says so. If they were the last, there is no list to show.
    fn list_duplicates(&mut self, merged: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let theme = self.theme;
        let view = cx.new(|cx| Duplicates::new(theme, cx));
        cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
            DuplicatesEvent::Review(group) => this.merge_group(group.clone(), true, window, cx),
            DuplicatesEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        let (asked, own) = (view.downgrade(), view.entity_id());
        let search = self.ask_library(
            &shelf,
            window,
            cx,
            |shelf| Box::pin(async move { duplicate_groups(&shelf.library) }),
            move |this, found, window, cx| {
                if merged && found.as_ref().is_ok_and(|groups| groups.is_empty()) && this.shows_dialog(own) {
                    return this.close_dialog(window, cx);
                }
                asked
                    .update(cx, |view, cx| match found {
                        Ok(groups) => view.offer(groups, cx),
                        Err(why) => view.step = Step::Failed(why.to_string()),
                    })
                    .ok();
            },
        );
        view.update(cx, |view, _| view.asking = Some(search));
        self.show_dialog(&view, window, cx);
    }

    /// The other notes of the source in sight, if there are.
    pub(super) fn merge_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.source_or_say(cx) else { return };
        self.flush(cx);
        let Some(shelf) = self.library.shelf.clone() else { return };
        self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let groups = duplicate_groups(&shelf.library)?;
                    Ok(groups.into_iter().find(|group| group.paths.contains(&note)))
                })
            },
            |this, found, window, cx| match found {
                Ok(Some(group)) => this.merge_group(group, false, window, cx),
                Ok(None) => {
                    let none = tr("No duplicate of this reference was found", "Aucun doublon de cette référence");
                    this.say(Tone::Info, none, cx);
                }
                Err(why) => this.say(Tone::Failed, why.to_string(), cx),
            },
        )
        .detach();
    }

    /// The notes the user selected are of one source: he says so, no search does.
    pub(super) fn merge_selected(&mut self, notes: Vec<VaultPath>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let mut paths: Vec<VaultPath> = notes.into_iter().filter(|note| shelf.library.is_reference(note)).collect();
        paths.sort();
        if paths.len() < 2 {
            let two =
                tr("Select two references or more to merge them", "Sélectionnez au moins deux références à fusionner");
            return self.say(Tone::Info, two, cx);
        }
        self.merge_group(DuplicateGroup { paths, pairs: Vec::new() }, false, window, cx);
    }

    /// `listed`: from the list of duplicates, which comes back after.
    pub(super) fn merge_group(
        &mut self,
        group: DuplicateGroup,
        listed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let (theme, keep) = (self.theme, keeper(&shelf, &group));
        let view = cx.new(|cx| Merge::new(group, theme, cx));
        cx.subscribe_in(&view, window, move |this, view, event, window, cx| match event {
            MergeEvent::Plan(keep, ticket) => this.plan_merge(view, keep.clone(), *ticket, window, cx),
            MergeEvent::Merge(plans) => this.merge_now(view, plans.clone(), listed, window, cx),
            MergeEvent::Cancel if listed => this.review_duplicates(window, cx),
            MergeEvent::Cancel => this.close_dialog(window, cx),
            MergeEvent::GiveUp => this.give_up_job(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
        if let Some(keep) = keep {
            view.update(cx, |view, cx| view.keep(keep, cx));
        }
    }

    fn plan_merge(
        &mut self,
        view: &Entity<Merge>,
        keep: VaultPath,
        ticket: Ticket,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shelf) = self.library.shelf.clone() else { return };
        let (asked, others) = (view.downgrade(), view.read(cx).others(&keep));
        let task = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| {
                Box::pin(async move { others.iter().map(|other| plan_merge(&shelf.library, &keep, other)).collect() })
            },
            move |_, plans: Result<Vec<MergePlan>, LibraryError>, _, cx| {
                let plans = plans.map_err(|why| why.to_string());
                asked.update(cx, |view, cx| view.planned(ticket, plans, cx)).ok();
            },
        );
        view.update(cx, |view, _| view.asking = Some(task));
    }

    fn merge_now(
        &mut self,
        view: &Entity<Merge>,
        plans: Vec<MergePlan>,
        listed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(keep) = plans.first().map(|plan| plan.keep.clone()) else { return };
        // The links of any note may be pointed at the one that stays.
        if !self.ready_for_library(None, cx) {
            return;
        }
        let Some(shelf) = self.library.shelf.clone() else { return };
        // The one that is read goes: the one that stays takes its tab.
        let here = self.pane().path.as_ref().and_then(|path| shelf.index().vault().relative(path));
        let open = here.is_some_and(|here| plans.iter().any(|plan| plan.drop == here)).then(|| keep.clone());
        let started = self.start_whole_job(
            tr("Merging the references", "Fusion des références"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let series = shelf.series();
                    let done = merge(&series.library.exclusive().await?, &plans);
                    Ok((done, series.kept.clone()))
                })
            },
            move |this, done: Result<(MergeOutcome, _), _>, window, cx| {
                let shown = this.dialog_of::<Merge>().is_some();
                let (done, kept) = match done {
                    Ok(done) => done,
                    Err(why) => {
                        if shown {
                            this.close_dialog(window, cx);
                        }
                        let stopped = why == LibraryError::Cancelled;
                        return (!stopped).then(|| Finished::said(Tone::Failed, why.to_string()));
                    }
                };
                let whole = done.stopped.is_none();
                match (shown, listed && whole) {
                    (true, true) => this.list_duplicates(true, window, cx),
                    (true, false) => this.close_dialog(window, cx),
                    _ => {}
                }
                let tone = if whole { Tone::Done } else { Tone::Failed };
                let said = Finished::undoable(tone, done.message(&keep), kept);
                Some(Finished { open: open.filter(|_| done.merged > 0 && !listed), ..said })
            },
        );
        if started {
            view.update(cx, |view, cx| {
                view.step = Step::Running(tr("Merging", "Fusion en cours").into());
                cx.notify();
            });
        }
    }
}
