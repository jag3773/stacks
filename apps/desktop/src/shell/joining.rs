//! One note made of two, two made of one, and one drawn at random.

use std::hash::{BuildHasher, Hasher, RandomState};

use super::*;
use store::{StoreError, relink::Merged};

impl Shell {
    /// Opens a note drawn at random: neither the one shown, nor a template, nor an empty one.
    pub(super) fn random_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.notes.len();
        let start = RandomState::new().build_hasher().finish() as usize % count.max(1);
        let shown = self.pane().path.clone();
        // From the drawn one to the next that will do: the whole list is not read.
        let drawn = (0..count).map(|step| &self.notes[(start + step) % count]).find(|note| {
            !note.blank && !self.excluded(&note.path) && Some(&note.path) != shown.as_ref() && !self.is_template(note)
        });
        match drawn.map(|note| note.path.clone()) {
            Some(path) => self.open(&path, window, cx),
            None => self.say(Tone::Info, tr("No other note to open", "Aucune autre note à ouvrir"), cx),
        }
    }

    /// The selection, or what follows the cursor, goes to a new note of the same folder, a link in its place. Its
    /// name is asked, that of its first line proposed.
    // ponytail: the links that led to a heading of this part still name the first note; have them follow with
    // `Index::follow_heading` across two notes if it is asked for.
    pub(super) fn split_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() || !self.pane().shows_note() || self.pane().path.is_none() {
            return;
        }
        let editor = self.pane().editor.read(cx);
        let Some(part) = editor.part_to_split() else {
            let said = tr("Nothing to split after the cursor", "Rien à séparer après le curseur");
            return self.say(Tone::Info, said, cx);
        };
        let name = vault::title_of(&editor.text()[part]);
        let label = tr("Name of the new note", "Nom de la nouvelle note");
        self.ask(label, &name, window, cx, |this, name, window, cx| {
            window.focus(&this.pane().editor.focus_handle(cx), cx);
            this.split_into(&name, cx);
        });
    }

    fn split_into(&mut self, name: &str, cx: &mut Context<Self>) {
        let (Some(index), Some(path)) = (self.indexing.index.clone(), self.pane().path.clone()) else { return };
        let editor = self.pane().editor.read(cx);
        let Some(part) = editor.part_to_split() else { return };
        // Anywhere in the vault: the link left here must lead to the new note and to no other.
        if self.wiki_path(name).is_some() {
            let said = tr("A note already has the name", "Une note porte déjà le nom");
            return self.say(Tone::Failed, format!("{said} {}", logic::lang::quoted(name)), cx);
        }
        let text = &editor.text()[part.clone()];
        let titled = text.starts_with('#') && vault::title_of(text) == name;
        // Its lines end as those of the note it leaves.
        let end = if editor.text().contains("\r\n") { "\r\n" } else { "\n" };
        let title = if titled { String::new() } else { vault::new_note_text(name).replace('\n', end) };
        let text = format!("{title}{text}{end}");
        let to = path.with_file_name(format!("{name}.md"));
        let made = match index.vault().relative(&to) {
            Some(new) => index.vault().create(&new, text.as_bytes()),
            None => Err(StoreError::Outside(store::VaultPath::root())),
        };
        // The new note first: a kill in between leaves the text twice, never lost.
        if let Err(e) = made {
            let what = tr("Note not created", "Note non créée");
            return self.say(
                Tone::Failed,
                logic::lang::colon(format!("{what} {}", logic::lang::quoted(name)), e.why()),
                cx,
            );
        }
        let link = self.link_to(&to, path.parent().unwrap_or(Path::new("")), false);
        self.pane().editor.update(cx, |editor, cx| editor.replace_part(part, &link, cx));
        self.learn(&to, &text);
        self.touched(&to);
        self.pane_mut().dirty = true;
        self.flush(cx);
        self.files_changed(cx);
        self.say(Tone::Done, format!("{} {name}", tr("New note:", "Nouvelle note :")), cx);
    }

    /// Asks which note the open one goes into.
    pub(super) fn choose_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.pane().path.clone().filter(|_| self.pane().shows_note()) else { return };
        let entries: Vec<Entry> = self
            .by_recency()
            .into_iter()
            .filter(|note| note.path != from && !self.is_template(note))
            .map(|note| Entry { name: note.name.clone(), path: note.path.clone(), ..Entry::default() })
            .collect();
        if entries.is_empty() {
            return self.say(Tone::Info, tr("No other note to merge into", "Aucune autre note où fusionner"), cx);
        }
        let notes: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
        let label = format!(
            "{} {}",
            tr("Merge into another note:", "Fusionner dans une autre note :"),
            logic::lang::quoted(vault::stem(&from))
        );
        let (theme, root) = (self.theme, self.vault.clone().unwrap_or_default());
        let palette = cx.new(|cx| Palette::choose_entries(&label, entries, 0, None, theme, cx).with_root(root));
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            if matches!(event, PaletteEvent::Preview(_)) {
                return;
            }
            let into = palette.read(cx).chosen().and_then(|at| notes.get(at)).cloned();
            this.palette = None;
            this.focus_pane(this.active, window, cx);
            if let (PaletteEvent::Submit(_), Some(into)) = (event, into) {
                this.merge_into(from.clone(), into, window, cx);
            }
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    /// Has `from` put at the end of `into`, in the background (`Index::merge_note`).
    fn merge_into(&mut self, from: PathBuf, into: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return };
        self.keep_card(cx);
        self.flush(cx);
        // What could not be saved is not in the file: it would be missing from the merge.
        if self.panes.iter().any(|pane| pane.dirty && pane.path.as_ref().is_some_and(|p| *p == from || *p == into)) {
            return;
        }
        let waiting: Vec<PathBuf> = self.indexing.look.paths.iter().cloned().collect();
        let all = self.indexing.look.all;
        let vault = self.vault.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (old, new) = (from.clone(), into.clone());
            let work = move || {
                let vault = index.vault();
                let inside = |path: &Path| vault.relative(path).ok_or(StoreError::Outside(store::VaultPath::root()));
                let (old, new) = (inside(&old)?, inside(&new)?);
                index.renaming(|index_now| {
                    if all {
                        index_now.refresh()?;
                    } else {
                        index_now.apply(&waiting.iter().filter_map(|path| vault.relative(path)).collect::<Vec<_>>())?;
                    }
                    let _held = index.hold();
                    index_now.merge_note(&old, &new)
                })
            };
            let done = cx.background_executor().spawn(async move { work() }).await;
            this.update_in(cx, |this, window, cx| {
                // Another vault was opened meanwhile: the merge is done, and is nothing to it.
                if this.vault == vault {
                    this.merged_into(&from, &into, done, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn merged_into(
        &mut self,
        from: &Path,
        into: &Path,
        done: Result<Merged, StoreError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut merged = match done {
            Ok(merged) => merged,
            Err(e) => {
                let what = tr("Not merged", "Fusion impossible");
                return self.say(
                    Tone::Failed,
                    logic::lang::colon(format!("{what} {}", logic::lang::quoted(vault::stem(from))), e.why()),
                    cx,
                );
            }
        };
        let Some(index) = self.indexing.index.clone() else { return };
        merged.texts.iter().for_each(|text| self.touched(&index.vault().absolute(&text.note)));
        self.touched(from);
        self.forget_notes(|path| path == from);
        self.recent.retain(|path| path != from);
        self.history.remove(from);
        self.reread_panes(cx);
        // The tab of the note it went into takes the place of the one that went.
        let shown = self.pane_showing(from).filter(|&tab| !self.panes[tab].dirty);
        if let Some(tab) = shown {
            self.panes[tab].path = None;
            self.active = tab;
            self.open(into, window, cx);
            // The new tab opens after the active one: this one kept its place.
            if self.active != tab {
                self.close_tab(tab, window, cx);
            }
        }
        self.files_changed(cx);
        for (note, e) in std::mem::take(&mut merged.failed) {
            let what = tr("Links not updated in", "Liens non mis à jour dans");
            self.say(
                Tone::Failed,
                logic::lang::colon(format!("{what} {}", logic::lang::quoted(note.stem())), e.why()),
                cx,
            );
        }
        let said = format!(
            "{} {} {}",
            logic::lang::quoted(vault::stem(from)),
            tr("merged into", "fusionnée dans"),
            logic::lang::quoted(vault::stem(into))
        );
        let trashed = index.vault().absolute(&merged.trashed);
        self.merged = Some(merged);
        self.say_undoable(Tone::Done, said, Some((trashed, from.to_path_buf())), cx);
    }

    /// The last merge is undone: the note comes back, and the texts it changed, except those written since.
    pub(super) fn undo_merge(&mut self, cx: &mut Context<Self>) {
        self.flush(cx);
        let Some((merged, index)) = self.merged.take().zip(self.indexing.index.clone()) else {
            return self.say(Tone::Info, tr("No merge to undo", "Aucune fusion à annuler"), cx);
        };
        let vault = self.vault.clone();
        cx.spawn(async move |this, cx| {
            let (merged, done) = cx
                .background_executor()
                .spawn(async move {
                    let done = index.renaming(|index_now| {
                        let _held = index.hold();
                        index_now.undo_merge(&merged)
                    });
                    (merged, done)
                })
                .await;
            this.update(cx, |this, cx| {
                if this.vault != vault {
                    return;
                }
                let done = match done {
                    Ok(done) => done,
                    Err(e) => {
                        let what = tr("Merge not undone", "Fusion non annulée");
                        this.say(Tone::Failed, logic::lang::colon(what, e.why()), cx);
                        // The name may be free again later.
                        this.merged = Some(merged);
                        return;
                    }
                };
                let Some(index) = this.indexing.index.clone() else { return };
                let changed = done.rewritten.iter().chain([&merged.from]);
                changed.for_each(|note| this.touched(&index.vault().absolute(note)));
                this.reread_panes(cx);
                this.files_changed(cx);
                let said = tr("Merge undone:", "Fusion annulée :");
                this.say(Tone::Done, format!("{said} {}", logic::lang::quoted(merged.from.stem())), cx);
                for (note, _) in done.failed {
                    let what = tr("Written since, left as it is:", "Modifiée depuis, laissée telle quelle :");
                    this.say(Tone::Info, format!("{what} {}", logic::lang::quoted(note.stem())), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `trashed` is the note of the last merge: to put it back is to undo the merge.
    pub(super) fn is_merged(&self, trashed: &Path) -> bool {
        let at = |merged: &Merged| self.indexing.index.as_ref().map(|index| index.vault().absolute(&merged.trashed));
        self.merged.as_ref().and_then(at).as_deref() == Some(trashed)
    }
}
