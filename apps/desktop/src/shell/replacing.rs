//! Replacing in the whole vault, and undoing it. Each note is read when it is counted and again when it is
//! written, off the UI thread: one that changed in between is left as it is, and said.

use super::*;
use logic::search::{Swap, swap_except};
use store::{Expect, Stamp, StoreError, Vault, VaultPath};

/// A note where the search was found: the state it was in, and the matches set aside.
#[derive(Clone)]
struct Planned {
    path: PathBuf,
    note: VaultPath,
    stamp: Stamp,
    skip: Vec<usize>,
}

/// What a replacement did, or its undoing.
#[derive(Default)]
struct Outcome {
    /// Each note written: its text before and after.
    written: Vec<(PathBuf, String, String)>,
    count: usize,
    /// Notes that changed since they were counted.
    changed: usize,
    failed: Vec<(PathBuf, StoreError)>,
}

/// The matches in these notes, and what to replace.
fn plan(vault: &Vault, notes: Vec<(PathBuf, Vec<usize>)>, swap: &Swap) -> (Vec<Planned>, usize) {
    let mut total = 0;
    let found = notes.into_iter().filter_map(|(path, skip)| {
        let note = vault.relative(&path)?;
        let (text, stamp) = vault.read_text_stamped(&note).ok()?;
        total += swap_except(&text, swap, &skip)?.1;
        Some(Planned { path, note, stamp, skip })
    });
    let found = found.collect();
    (found, total)
}

fn replace(vault: &Vault, planned: Vec<Planned>, swap: &Swap) -> Outcome {
    let mut done = Outcome::default();
    for Planned { path, note, stamp, skip } in planned {
        let written = vault.read_text_stamped(&note).and_then(|(old, now)| {
            if now != stamp {
                return Err(StoreError::ChangedOnDisk(note.clone()));
            }
            let Some((new, count)) = swap_except(&old, swap, &skip) else { return Ok(None) };
            vault.write_expecting(&note, new.as_bytes(), Expect::Content(old.as_bytes()))?;
            Ok(Some((old, new, count)))
        });
        match written {
            Ok(Some((old, new, count))) => {
                done.count += count;
                done.written.push((path, old, new));
            }
            Ok(None) => {}
            Err(StoreError::ChangedOnDisk(_)) => done.changed += 1,
            Err(e) => done.failed.push((path, e)),
        }
    }
    done
}

/// Each note gets its old text back, if it still has the new one.
fn restore(vault: &Vault, swapped: Vec<(PathBuf, String, String)>) -> Outcome {
    let mut done = Outcome::default();
    for (path, old, new) in swapped {
        let back = vault
            .relative(&path)
            .ok_or(StoreError::Outside(VaultPath::root()))
            .and_then(|note| vault.write_expecting(&note, old.as_bytes(), Expect::Content(new.as_bytes())));
        match back {
            Ok(_) => done.written.push((path, new, old)),
            Err(_) => done.changed += 1,
        }
    }
    done
}

impl Shell {
    /// Replace in the whole vault: counts first, and writes only once the count is accepted.
    pub(super) fn replace_in_vault(&mut self, swap: Swap, window: &mut Window, cx: &mut Context<Self>) {
        // The matches set aside in the panel's results of this same search stay as they are.
        let searched = self.notes.iter().filter(|note| !self.excluded(&note.path));
        let notes = searched.map(|note| (note.path.clone(), self.set_aside(&note.path, &swap))).collect();
        self.count_then(notes, swap, window, cx, |this, planned, count, swap, window, cx| {
            if count == 0 {
                let what = tr("Nothing to replace in the vault", "Rien à remplacer dans le coffre");
                return this.say(Tone::Info, what, cx);
            }
            let title = logic::lang::colon(format!("{} {count} · notes", tr("Matches:", "Passages :")), planned.len());
            let options =
                vec![tr("Replace them all", "Tout remplacer").to_string(), tr("Cancel", "Annuler").to_string()];
            let theme = this.theme;
            let palette = cx.new(|cx| Palette::choose(&title, options, "", theme, cx));
            cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
                if matches!(event, PaletteEvent::Preview(_)) {
                    return;
                }
                let agreed = matches!(event, PaletteEvent::Submit(_)) && palette.read(cx).chosen() == Some(0);
                this.palette = None;
                window.focus(&this.pane().editor.focus_handle(cx), cx);
                if agreed {
                    this.swap_notes(planned.clone(), swap.clone(), cx);
                }
                cx.notify();
            })
            .detach();
            window.focus(&palette.focus_handle(cx), cx);
            this.palette = Some(palette);
            cx.notify();
        });
    }

    /// Replaces in one note at once.
    pub(super) fn replace_in_note(&mut self, path: PathBuf, swap: Swap, window: &mut Window, cx: &mut Context<Self>) {
        let notes = vec![(path.clone(), self.set_aside(&path, &swap))];
        self.count_then(notes, swap, window, cx, |this, planned, _, swap, _, cx| this.swap_notes(planned, swap, cx));
    }

    /// Reads these notes in the background, then has `then` go on with what was found.
    fn count_then(
        &mut self,
        notes: Vec<(PathBuf, Vec<usize>)>,
        swap: Swap,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Vec<Planned>, usize, Swap, &mut Window, &mut Context<Self>) + 'static,
    ) {
        // The open note is saved first: the replacement starts from what is on screen.
        self.flush(cx);
        let Some(vault) = self.indexing.index.as_ref().map(|index| index.vault().clone()) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let wanted = swap.clone();
            let found = cx.background_executor().spawn(async move { plan(&vault, notes, &wanted) }).await;
            this.update_in(cx, |this, window, cx| then(this, found.0, found.1, swap, window, cx)).ok();
        })
        .detach();
    }

    /// Writes the new text of each note, and keeps the old one.
    // ponytail: the texts before and after stay in memory until the next replacement, to undo it; kept in a
    // file of the cache if replacing in thousands of long notes ever weighs.
    fn swap_notes(&mut self, planned: Vec<Planned>, swap: Swap, cx: &mut Context<Self>) {
        self.flush(cx);
        let Some(index) = self.indexing.index.clone() else { return };
        self.swapped.clear();
        cx.spawn(async move |this, cx| {
            let work = async move { replace(index.vault(), planned, &swap) };
            let done = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                let mut said = logic::lang::colon(
                    format!("{} {} · notes", tr("Replaced:", "Remplacés :"), done.count),
                    format!("{} ({})", done.written.len(), tr("the palette can undo it", "la palette peut l'annuler")),
                );
                said += &left_alone(done.changed);
                this.say(Tone::Done, said, cx);
                for (path, e) in &done.failed {
                    let what = tr("Not rewritten:", "Non réécrite :");
                    this.say(Tone::Failed, logic::lang::colon(format!("{what} {}", path.display()), e.why()), cx);
                }
                this.after_swap(&done.written, cx);
                this.swapped = done.written;
            })
            .ok();
        })
        .detach();
    }

    /// There is a replacement to undo, and it was made in the open vault.
    pub(super) fn swapped_here(&self) -> bool {
        let root = self.vault.as_ref();
        self.swapped.first().is_some_and(|(path, ..)| root.is_some_and(|root| path.starts_with(root)))
    }

    /// Undoes the last vault replacement: each note gets its previous text back, except those changed since,
    /// left as they are. Made in another vault, it waits for that one to be open again.
    pub(super) fn undo_swap(&mut self, cx: &mut Context<Self>) {
        if !self.swapped.is_empty() && !self.swapped_here() {
            let elsewhere = tr(
                "The last replacement was made in another vault: switch to it to undo it",
                "Le dernier remplacement a été fait dans un autre coffre : passez à celui-ci pour l'annuler",
            );
            return self.say(Tone::Info, elsewhere, cx);
        }
        if self.swapped.is_empty() {
            return self.say(Tone::Info, tr("No replacement to undo", "Aucun remplacement à annuler"), cx);
        }
        // The old texts are given up only to what writes them: without the index they wait.
        let Some(index) = self.indexing.index.clone() else {
            return match self.scanning {
                true => {
                    let wait = tr(
                        "The vault is still being read: try again in a moment",
                        "Lecture du coffre en cours : réessayez dans un instant",
                    );
                    self.say(Tone::Info, wait, cx)
                }
                false => self.say(Tone::Failed, tr("The vault cannot be read", "Le coffre ne peut pas être lu"), cx),
            };
        };
        self.flush(cx);
        let swapped = std::mem::take(&mut self.swapped);
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { restore(index.vault(), swapped) }).await;
            this.update(cx, |this, cx| {
                this.after_swap(&done.written, cx);
                let said = format!("{} {}", tr("Notes restored:", "Notes rétablies :"), done.written.len());
                this.say(Tone::Done, said + &left_alone(done.changed), cx);
            })
            .ok();
        })
        .detach();
    }

    /// After notes are rewritten: the lists and the open ones follow. The names are left as they are.
    fn after_swap(&mut self, written: &[(PathBuf, String, String)], cx: &mut Context<Self>) {
        written.iter().for_each(|(path, _, new)| self.note_rewritten(path, new));
        self.graph_changed(cx);
        self.reread_panes(cx);
        cx.notify();
    }
}

fn left_alone(changed: usize) -> String {
    match changed {
        0 => String::new(),
        n => {
            format!(" · {} {n}", tr("changed since, left as they are:", "modifiées depuis, laissées telles quelles :"))
        }
    }
}
