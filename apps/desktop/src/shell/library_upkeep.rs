//! One reference put right: its metadata looked up again, its citekey and its name made again.

use ::library::{manual::FieldChange, traits::LibraryError};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{
    choose::{Change, Choose, ChooseEvent},
    dialog::Step,
};
use library_jobs::Finished;

/// What a lookup would change in the note.
async fn look_again(shelf: &Shelf, note: &VaultPath) -> Result<Vec<FieldChange>, LibraryError> {
    let Some(id) = shelf.library.identifier_of(note) else {
        let none =
            tr("This reference has no ISBN, DOI or address.", "Cette référence n'a ni ISBN, ni DOI, ni adresse.");
        return Err(LibraryError::Invalid(none.into()));
    };
    let found = shelf.look_up(&id).await;
    match found.data {
        Some(data) => Ok(shelf.library.refresh_changes(note, &data)),
        None => {
            let nothing = format!("{} {}.", tr("Nothing was found for", "Rien n'a été trouvé pour"), id.value);
            let silent = library_add::silent(&found.failed);
            Err(LibraryError::Invalid(format!("{nothing} {silent}").trim().into()))
        }
    }
}

impl Shell {
    /// The command, on the source in sight.
    pub(super) fn refresh_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.source_or_say(cx) {
            self.refresh_note(note, window, cx);
        }
    }

    /// Looks the source up again, and shows what differs. Nothing is written before the user chose.
    pub(super) fn refresh_note(&mut self, note: VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(cx);
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let title = format!("{} {}", tr("Refresh", "Actualiser"), note.stem());
        let step = Step::Loading(tr("Looking the source up", "Recherche de la source").into());
        let found: Arc<std::sync::OnceLock<Vec<FieldChange>>> = Arc::default();
        let view = self.show_choices(title, tr("Apply", "Appliquer"), step, window, cx, {
            let (note, found) = (note.clone(), found.clone());
            move |this, chosen, window, cx| {
                let changes = found.get().map(Vec::as_slice).unwrap_or_default();
                let changes = chosen.iter().filter_map(|&at| changes.get(at).cloned()).collect();
                this.apply_refresh(note.clone(), changes, window, cx);
            }
        });
        let asked = view.downgrade();
        let search = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(async move { look_again(&shelf, &note).await }),
            move |_, changes, _, cx| {
                asked
                    .update(cx, |view, cx| match changes {
                        Ok(changes) => {
                            let about = match changes.is_empty() {
                                true => {
                                    tr("The note already says what was found.", "La note dit déjà ce qui a été trouvé.")
                                }
                                false => tr(
                                    "What is empty is filled. Switch on what should replace what you have.",
                                    "Ce qui est vide est rempli. Activez ce qui doit remplacer vos valeurs.",
                                ),
                            };
                            let rows = changes.iter().map(|c| Change {
                                name: c.label.clone(),
                                was: Some(c.current.text()).filter(|was| !was.is_empty()),
                                now: c.proposed.text(),
                                on: c.fills,
                            });
                            view.offer(about, rows.collect(), cx);
                            found.set(changes).ok();
                        }
                        Err(why) => view.step = Step::Failed(why.to_string()),
                    })
                    .ok();
            },
        );
        view.update(cx, |view, _| view.asking = Some(search));
    }

    fn apply_refresh(
        &mut self,
        note: VaultPath,
        changes: Vec<FieldChange>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.ready_for_library(Some(std::slice::from_ref(&note)), cx) {
            return;
        }
        let (name, count) = (note.stem().to_string(), changes.len());
        self.start_whole_job(
            tr("Refreshing the reference", "Actualisation de la référence"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let series = shelf.series();
                    series.library.exclusive().await?.apply_changes(&note, &changes)?;
                    Ok(series.kept.clone())
                })
            },
            move |_, done, _, _| match done {
                Ok(kept) => {
                    let what = logic::lang::plural(
                        count,
                        ("property updated", "propriété mise à jour"),
                        ("properties updated", "propriétés mises à jour"),
                    );
                    let said = logic::lang::colon(name, format!("{} {what}", logic::lang::number(count)));
                    Some(Finished::undoable(Tone::Done, said, kept))
                }
                Err(LibraryError::Cancelled) => None,
                Err(why) => Some(Finished::said(Tone::Failed, why.to_string())),
            },
        );
    }

    /// The command, on the source in sight.
    pub(super) fn new_citekey_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.source_or_say(cx) {
            self.new_citekey(note, window, cx);
        }
    }

    pub(super) fn new_citekey(&mut self, note: VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready_for_library(None, cx) {
            return;
        }
        self.start_whole_job(
            tr("Making the citekey", "Création de la clé"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let series = shelf.series();
                    let named = series.library.exclusive().await?.regenerate_citekey(&note)?;
                    Ok((named.citekey, series.kept.clone()))
                })
            },
            |_, done, _, _| match done {
                Ok((key, kept)) if !kept.is_whole() => {
                    let same = tr("The citekey is already", "La clé est déjà");
                    Some(Finished::said(Tone::Info, format!("{same} {key}")))
                }
                Ok((key, kept)) => {
                    let said = format!("{} {key}", tr("New citekey:", "Nouvelle clé :"));
                    Some(Finished::undoable(Tone::Done, said, kept))
                }
                Err(LibraryError::Cancelled) => None,
                Err(why) => Some(Finished::said(Tone::Failed, why.to_string())),
            },
        );
    }

    /// The note takes the name its citekey gives it, in the same folder.
    pub(super) fn rename_source(&mut self, note: VaultPath, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready_for_library(None, cx) {
            return;
        }
        self.start_whole_job(
            tr("Renaming the reference", "Renommage de la référence"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let series = shelf.series();
                    let to = series.library.exclusive().await?.move_to(&note, &note.parent(), &name)?;
                    Ok((to, series.kept.clone()))
                })
            },
            |_, done, _, _| match done {
                Ok((to, kept)) => {
                    let said = format!("{} {}", tr("Renamed to", "Renommée en"), to.stem());
                    Some(Finished::undoable(Tone::Done, said, kept))
                }
                Err(LibraryError::Cancelled) => None,
                Err(why) => Some(Finished::said(Tone::Failed, why.to_string())),
            },
        );
    }

    /// The dialog of changes to choose from. It closes, then `act` gets those chosen.
    pub(super) fn show_choices(
        &mut self,
        title: String,
        answer: &'static str,
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Shell, &[usize], &mut Window, &mut Context<Shell>) + 'static,
    ) -> Entity<Choose> {
        let theme = self.theme;
        let view = cx.new(|cx| Choose::new(title, answer, step, theme, cx));
        cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.close_dialog(window, cx);
            if let ChooseEvent::Apply(chosen) = event {
                act(this, chosen, window, cx);
            }
        })
        .detach();
        self.show_dialog(&view, window, cx);
        view
    }
}
