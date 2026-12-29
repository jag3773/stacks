//! Open notes and the library: what is typed is saved before the library writes, and the tabs follow the names it
//! gives.

use super::*;
use crate::views::library::report::Report;
use ::library::traits::LibraryError;
use library_jobs::Finished;
use store::VaultPath;

impl Shell {
    /// Before the library changes `notes` (`None`: any of them): what is typed in them is saved. False, and says
    /// so, when one could not be: it would be made again under its old name, or miss what is typed.
    pub(super) fn ready_for_library(&mut self, notes: Option<&[VaultPath]>, cx: &mut Context<Self>) -> bool {
        self.each_pane(|this| this.keep_card(cx));
        self.flush(cx);
        let Some(index) = self.indexing.index.clone() else { return false };
        let concerned = |path: &Path| {
            notes.is_none_or(|notes| index.vault().relative(path).is_some_and(|path| notes.contains(&path)))
        };
        let unsaved = self.panes.iter().filter(|pane| pane.dirty).filter_map(|pane| pane.path.clone());
        let Some(path) = unsaved.into_iter().find(|path| concerned(path)) else { return true };
        let what = tr("could not be saved: nothing was changed", "n'a pas pu être enregistrée : rien n'a été changé");
        self.say(Tone::Failed, format!("{} {what}", logic::lang::quoted(vault::stem(&path))), cx);
        false
    }

    /// Where a job of the library moved the note called `path` here, if it did.
    pub(super) fn moved_by_library(&self, path: &Path) -> Option<PathBuf> {
        let shelf = self.library.shelf.as_ref()?;
        let vault = shelf.index().vault();
        let start = vault.relative(path)?;
        let end = shelf.moves().into_iter().fold(start.clone(), |at, (from, to)| if at == from { to } else { at });
        let to = vault.absolute(&end);
        (end != start && !path.exists() && to.exists()).then_some(to)
    }

    /// After the library wrote: the tabs, the lists and the history follow the names it gave, and the notes it
    /// changed are read again. A source it put in the trash leaves its tab, unless something is typed there.
    pub(super) fn follow_library_moves(&mut self, cx: &mut Context<Self>) {
        let Some(shelf) = self.library.shelf.clone() else { return };
        let vault = shelf.index().vault();
        for (from, to) in shelf.take_moves() {
            self.relocate(&vault.absolute(&from), &vault.absolute(&to), false, cx);
        }
        self.each_pane(|this| {
            let Some(path) = this.pane().path.clone().filter(|path| !this.pane().dirty && !path.exists()) else {
                return;
            };
            if vault.relative(&path).is_some_and(|note| shelf.library.is_reference(&note)) {
                this.touched(&path);
                this.forget_notes(|gone| *gone == path);
                this.recent.retain(|gone| *gone != path);
                this.history.remove(&path);
                this.pane_mut().path = None;
                this.new_note(String::new(), cx);
            }
        });
        self.reread_panes(cx);
        for pane in &self.panes {
            pane.editor.update(cx, |editor, cx| editor.refresh_embeds(cx));
        }
        self.files_changed(cx);
    }

    /// The library made this note, with this text: the lists have it at once.
    pub(super) fn made_by_library(&mut self, note: &Path, text: &str, cx: &mut Context<Self>) {
        self.learn(note, text);
        self.files_changed(cx);
    }

    /// « Undo » of a note just made: to the trash, where the trash's own « Undo » finds it, unless it was written in.
    pub(super) fn trash_new(&mut self, note: &Path, text: &str, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        self.each_pane(|this| this.keep_card(cx));
        self.flush(cx);
        if fs::read_to_string(note).is_ok_and(|now| now == text) {
            return self.trash(&root, note, cx);
        }
        let kept = tr("Written in since, left as it is:", "Modifiée depuis, laissée telle quelle :");
        self.say(Tone::Info, format!("{kept} {}", logic::lang::quoted(vault::stem(note))), cx);
    }

    /// « Undo » of the last import.
    pub(super) fn undo_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready_for_library(None, cx) {
            let still = tr("Save that note, then undo", "Enregistrez cette note, puis annulez");
            return self.offer_import_undo(still, cx);
        }
        let label = tr("Undoing the import", "Annulation de l'import");
        let still = tr("Not undone yet", "Pas encore annulé");
        let began = self.start_whole_job(
            label,
            window,
            cx,
            |shelf| Box::pin(async move { shelf.undo_import().await }),
            move |this, done, window, cx| {
                let done = match done {
                    Ok(done) => done,
                    // Not begun: the way back is still there.
                    Err(LibraryError::Cancelled) => {
                        this.offer_import_undo(still, cx);
                        return None;
                    }
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                this.forget_import();
                let number = logic::lang::number;
                let said = format!(
                    "{} {} {} · {} {}",
                    tr("Import undone:", "Import annulé :"),
                    number(done.restored),
                    tr("as before", "comme avant"),
                    number(done.trashed),
                    tr("in the trash", "à la corbeille"),
                );
                if !done.skipped.is_empty() {
                    let left = tr("Left as they are", "Laissées telles quelles").to_string();
                    let report =
                        Report { title: label.into(), line: said.clone(), sections: vec![(left, done.skipped)] };
                    this.show_report(report, window, cx);
                }
                Some(Finished::said(Tone::Done, said))
            },
        );
        if !began {
            self.offer_import_undo(still, cx);
        }
    }

    /// The import is not undone yet: `why`, with the way back again, on one message only.
    fn offer_import_undo(&mut self, why: &str, cx: &mut Context<Self>) {
        self.forget_import();
        self.say_with(Tone::Info, why, Some(Undo::Import), cx);
    }
}
