//! The vault: choosing it, its lists of notes, folders and files, icons, backup, trash, terminal.

use super::*;
use platform::{backup, config, signal, terminal};
use store::index::Listing;

impl Shell {
    /// Opens the window's door to `stacks mcp` (`platform::link`): an agent asks it to show a file of
    /// the vault. No door (no port to be had): the agent still writes, it just cannot show.
    pub(super) fn listen(&mut self, window: &Window, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let signal = Arc::new(signal::Signal::default());
        if let Err(e) = platform::link::open(asked.clone(), signal.clone()) {
            eprintln!("stacks: agent door closed: {e}");
            let why = logic::lang::io_reason(&e);
            self.say(
                Tone::Failed,
                format!(
                    "{} {why}",
                    tr("An agent cannot make Stacks show a note:", "Un agent ne peut pas faire afficher une note :")
                ),
                cx,
            );
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            loop {
                signal.wait(cx.background_executor().timer(Duration::from_secs(3600))).await;
                let each: Vec<platform::link::Asked> =
                    std::mem::take(&mut *asked.lock().unwrap_or_else(|e| e.into_inner()));
                for ask in each {
                    let Ok(answer) = this.update_in(cx, |this, window, cx| this.show_asked(&ask.path, window, cx))
                    else {
                        return;
                    };
                    let _ = ask.answer.send(answer);
                }
            }
        })
        .detach();
    }

    /// Shows a file an agent asked for (`path` absolute), in a tab of its own, and brings the
    /// window to the front.
    pub(super) fn show_asked(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(root) = self.vault.clone() else {
            return Err("Stacks has no vault open".into());
        };
        // The agent and the window may write the vault's path differently (a link, `/private` on macOS).
        let (Ok(canon_root), Ok(canon)) = (root.canonicalize(), path.canonicalize()) else {
            return Err(format!("no file at {}", path.display()));
        };
        let Ok(inside) = canon.strip_prefix(&canon_root) else {
            return Err(format!("Stacks has another vault open: {}", root.display()));
        };
        self.open(&root.join(inside), window, cx);
        window.activate_window();
        Ok(())
    }

    /// Aligns the app with the vault as just reread.
    pub(super) fn sync(
        &mut self,
        notes: Vec<Note>,
        mut dirs: Vec<PathBuf>,
        mut images: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        // Same notes, same tags, links and aliases? Each reread note is compared with the one we had
        // under its path, without copying or sorting anything.
        let had: std::collections::HashMap<&Path, &Note> = self.notes.iter().map(|n| (n.path.as_path(), n)).collect();
        let same = notes.len() == had.len()
            && notes.iter().all(|n| {
                had.get(n.path.as_path())
                    .is_some_and(|o| o.tags == n.tags && o.links == n.links && o.aliases == n.aliases)
            });
        dirs.sort();
        self.dirs.sort();
        images.sort();
        self.images.sort();
        if !same || dirs != self.dirs || images != self.images {
            self.replace_notes(notes, true);
            self.dirs = dirs;
            self.images = images;
            self.index_changed(cx);
            cx.notify();
        } else {
            // No name, tag or link changed, but the text may have: search and the health page follow it.
            self.replace_notes(notes, false);
            self.refresh_health(cx);
        }
        self.reread_panes(cx);
    }

    /// What the tabs show was perhaps rewritten elsewhere: it is reread where nothing is pending here.
    pub(super) fn reread_panes(&mut self, cx: &mut Context<Self>) {
        self.each_pane(|this| {
            // The shown table was rewritten elsewhere: it is reread if nothing is pending here.
            if let Some(sheet) = this.pane().sheet() {
                sheet.update(cx, |sheet, cx| sheet.reload_if_changed(cx));
            }
            // A failed canvas write still holds edits that must not be replaced by the disk.
            if !this.pane().canvas_dirty
                && let Some(canvas) = this.pane().drawing().cloned()
                && let Some(text) = this.pane().file_path().and_then(|path| fs::read_to_string(path).ok())
                && let Some(fresh) = Diagram::from_svg(&text)
            {
                canvas.update(cx, |canvas, cx| {
                    let same = fresh.to_svg(diagram::COLORS[0]) == canvas.diagram().to_svg(diagram::COLORS[0]);
                    if same || canvas.replace(fresh, cx) {
                        canvas.seen = store::keep::Seen::new(text.as_bytes());
                    }
                });
            }
            // The shown note was rewritten elsewhere: reread it. One typed in keeps its text: its next save
            // merges what the disk has (`take_outside`).
            if !this.pane().dirty
                && let Some(path) = &this.pane().path
                && let Ok(text) = fs::read_to_string(path)
                && text != this.pane().editor.read(cx).text()
            {
                this.reload(cx);
            }
        });
        crate::ui::pictures::follow(cx);
    }

    pub(super) fn set_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_close_window(window, cx) {
            return;
        }
        // Another vault: a single pane, on a new note.
        self.panes.truncate(1);
        self.active = 0;
        self.groups = vec![Group::of(0)];
        (self.layout, self.zoomed) = (Node::default(), None);
        self.closed.clear();
        // Its paths would name the files of the other vault.
        self.merged = None;
        self.vault = Some(root.clone());
        self.lost = None;
        self.remember_vault(&root);
        self.icons = vault::load_icons(&root).unwrap_or_default();
        self.replace_notes(Vec::new(), true);
        self.dirs.clear();
        self.images.clear();
        self.recent.clear();
        crate::ui::pictures::forget(cx);
        self.new_note(String::new(), cx);
        config::save_config(&root, &[]);
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        self.open_index(root, cx);
        self.open_stacks(window, cx);
    }

    /// The lists as the index had them at the last launch, with what was written here since the vault opened.
    pub(super) fn show_first(&mut self, known: Listing, cx: &mut Context<Self>) {
        let ours = std::mem::take(&mut self.notes);
        self.replace_notes(known.notes, true);
        for note in ours.into_iter().rev() {
            self.put_note(Some(&note.path.clone()), note);
        }
        (self.dirs, self.images, self.unreadable) = (known.folders, known.files, known.unread);
        self.index_changed(cx);
        cx.notify();
    }

    /// Creates the vault folder if it does not exist, then opens it: a folder already there is
    /// opened as is, nothing is written to it.
    pub(super) fn create_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match fs::create_dir_all(&root) {
            Ok(()) => self.switch_to(root, window, cx),
            Err(e) => {
                let what = tr("Cannot create the vault", "Impossible de créer le coffre");
                self.say(
                    Tone::Failed,
                    logic::lang::colon(format!("{what} {}", root.display()), logic::lang::io_reason(&e)),
                    cx,
                );
            }
        }
    }

    pub(super) fn choose_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Use this vault", "Choisir ce coffre").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(root) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| this.switch_to(root, window, cx)).ok();
            }
        })
        .detach();
    }

    /// Everything that must follow a change of the index (`notes`, `images`): the names offered
    /// by the editors, the graph and the health page. Call it after the change, never set `graph_stale` by hand.
    pub(super) fn index_changed(&mut self, cx: &mut Context<Self>) {
        self.push_names(cx);
        self.graph_changed(cx);
    }

    /// Only the graph follows: for a rewrite of note text, which leaves the names as they are
    /// (`index_changed` when a name, an alias or an image may have changed).
    pub(super) fn graph_changed(&mut self, cx: &mut Context<Self>) {
        (self.graph_stale, self.health_stale) = (true, true);
        self.refresh_graph(cx);
    }

    // The only places `self.notes` is written (the call to `index_changed` or `graph_changed`
    // stays with the caller, once per batch): each marks the graph stale when it can change it.

    /// The whole index replaced; `graph_changed` is false when only the text moved.
    pub(super) fn replace_notes(&mut self, notes: Vec<Note>, graph_changed: bool) {
        let same_order = || self.notes.iter().map(|n| &n.path).eq(notes.iter().map(|n| &n.path));
        self.indexing.shown.texts += u64::from(graph_changed || !same_order());
        self.indexing.shown.names += u64::from(graph_changed);
        self.notes = notes;
        self.graph_stale |= graph_changed;
        // Any text may empty a note or break its front matter: the health page looks again.
        self.health_stale = true;
    }

    /// The note at `path` was rewritten on disk with `text`: the lists follow, then the index.
    pub(super) fn note_rewritten(&mut self, path: &Path, text: &str) {
        self.touched(path);
        let template = self.vault.as_ref().is_some_and(|r| vault::in_templates(r, path));
        if let Some(note) = self.notes.iter_mut().find(|note| note.path == path) {
            *note =
                Note::from_text(note.name.clone(), note.path.clone(), SystemTime::now(), text.into(), template).light();
            self.indexing.shown.texts += 1;
        }
        (self.graph_stale, self.health_stale) = (true, true);
    }

    /// The app just made the note at `path`: it is listed without waiting for the index.
    pub(super) fn learn(&mut self, path: &Path, text: &str) {
        let template = self.vault.as_ref().is_some_and(|r| vault::in_templates(r, path));
        let note = Note::from_text(vault::stem(path), path.to_path_buf(), SystemTime::now(), text.into(), template);
        self.put_note(None, note);
    }

    /// These notes as the index has them now, or gone: one pass over the lists, however many they are, as a job
    /// of the library writes hundreds between two looks. True if a name to offer changed.
    pub(super) fn follow_notes(&mut self, rows: Vec<indexing::Row>) -> bool {
        self.health_stale |= !rows.is_empty();
        let only = (rows.len() == 1).then(|| rows[0].0.clone());
        let mut had: std::collections::HashMap<PathBuf, Option<Note>> =
            rows.iter().map(|(path, _)| (path.clone(), None)).collect();
        self.unreadable.retain(|(of, _)| !had.contains_key(of));
        // A note saved here is read again with the time of its file: still the first, it moves nothing.
        let first = |notes: &[Note]| only.as_ref().is_some_and(|one| notes.first().is_some_and(|n| n.path == *one));
        let was_first = first(&self.notes);
        let taken: Vec<Note> = self.notes.extract_if(.., |note| had.contains_key(&note.path)).collect();
        for note in taken {
            had.insert(note.path.clone(), Some(note));
        }
        let (mut renamed, mut fresh) = (false, Vec::with_capacity(rows.len()));
        let (mut names, mut texts, mut moved) = (false, false, false);
        for (path, row) in rows {
            let had = had.remove(&path).flatten();
            let Some((note, why)) = row else {
                renamed |= had.is_some();
                names |= had.is_some();
                continue;
            };
            self.unreadable.extend(why.map(|why| (path, why)));
            names |= had.is_none();
            texts |= had.as_ref().is_none_or(|had| {
                moved |= had.mtime != note.mtime;
                had.tags != note.tags || had.links != note.links || had.aliases != note.aliases
            });
            renamed |= had.as_ref().is_none_or(|had| had.aliases != note.aliases);
            self.graph_stale |= had.is_some_and(|had| had.links != note.links);
            fresh.push(note);
        }
        self.graph_stale |= renamed;
        // The list goes from the most recent to the oldest, and nearly all of it already does.
        if !fresh.is_empty() {
            self.notes.splice(0..0, fresh);
            self.notes.sort_by_key(|note| std::cmp::Reverse(note.mtime));
        }
        let moved = moved && !(was_first && first(&self.notes));
        self.indexing.shown.names += u64::from(names);
        self.indexing.shown.texts += u64::from(names || texts || moved);
        renamed
    }

    fn names_changed(&mut self) {
        self.indexing.shown.names += 1;
        self.indexing.shown.texts += 1;
    }

    /// The notes `gone` says leave the index.
    pub(super) fn forget_notes(&mut self, gone: impl Fn(&PathBuf) -> bool) {
        let left: Vec<PathBuf> = self.notes.iter().map(|n| n.path.clone()).filter(|path| gone(path)).collect();
        left.iter().for_each(|path| self.touched(path));
        self.notes.retain(|n| !gone(&n.path));
        self.names_changed();
        (self.graph_stale, self.health_stale) = (true, true);
    }

    /// Every note path moved by `shift` (a note or folder was renamed).
    pub(super) fn move_notes(&mut self, shift: impl Fn(&PathBuf) -> PathBuf) {
        for note in &mut self.notes {
            note.path = shift(&note.path);
            note.name = vault::stem(&note.path);
        }
        self.names_changed();
        (self.graph_stale, self.health_stale) = (true, true);
    }

    /// `fresh` (just saved) becomes the first note, in place of the one at `old` and of any at
    /// its own path. The graph is marked stale only if the note is new, renamed or linked
    /// differently.
    pub(super) fn put_note(&mut self, old: Option<&PathBuf>, fresh: Note) {
        old.into_iter().for_each(|path| self.touched(path));
        self.touched(&fresh.path);
        let known = self.notes.iter().find(|n| Some(&n.path) == old);
        if known.is_none_or(|n| n.path != fresh.path || n.links != fresh.links || n.aliases != fresh.aliases) {
            self.graph_stale = true;
        }
        let kept = known.is_some_and(|n| n.path == fresh.path);
        let first = self.notes.first().is_some_and(|n| n.path == fresh.path);
        let same = known.is_some_and(|n| n.tags == fresh.tags && n.links == fresh.links && n.aliases == fresh.aliases);
        self.indexing.shown.names += u64::from(!kept);
        self.indexing.shown.texts += u64::from(!(kept && first && same));
        // Any text may empty a note or break its front matter: the health page looks again.
        self.health_stale = true;
        self.notes.retain(|n| Some(&n.path) != old && n.path != fresh.path);
        self.notes.insert(0, fresh.light());
    }

    pub(super) fn push_names(&mut self, cx: &mut Context<Self>) {
        self.push_names_to(0..self.panes.len(), cx);
    }

    /// The same, to some tabs only: a new tab gets them without the others laying out again.
    pub(super) fn push_names_to(&mut self, tabs: std::ops::Range<usize>, cx: &mut Context<Self>) {
        // Aliases are offered after `[[` like names.
        let notes: Vec<&Note> = self.notes.iter().filter(|n| !self.is_template(n)).collect();
        let names: Vec<String> =
            notes.iter().map(|n| n.name.clone()).chain(notes.iter().flat_map(|n| n.aliases.iter().cloned())).collect();
        let pictures = vault::pictures(&self.images);
        // Notes and their aliases, for the sections embedded from them.
        let sources = logic::wiki::by_key(notes.iter().copied())
            .into_iter()
            .map(|(key, i)| (key.as_str().to_string(), notes[i].path.clone()))
            .collect();
        let lookups =
            std::rc::Rc::new(crate::views::editor::VaultLookups::new(names, &pictures, sources, self.habits.clone()));
        let me = |pane: &Pane| pane.path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().to_string());
        for pane in &self.panes[tabs] {
            let me = me(pane);
            pane.editor.update(cx, |e, _| e.set_vault(lookups.clone(), me));
        }
    }

    /// Tells the editor where to look for images: next to the note, then in the vault.
    pub(super) fn push_dirs(&mut self, cx: &mut Context<Self>) {
        let note_dir = self.pane().path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let dirs = note_dir.into_iter().chain(self.vault.clone()).collect();
        let me = self.pane().path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().to_string());
        self.pane().editor.update(cx, |e, _| {
            e.set_dirs(dirs);
            e.set_trail(me);
        });
    }

    /// Puts the note at the head of the recent ones and saves the list.
    pub(super) fn touch(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(200);
        if let Some(root) = &self.vault {
            config::save_config(root, &self.recent);
        }
    }

    /// The notes, from the most recently opened to the oldest; those never
    /// opened follow, by modification date.
    pub(super) fn by_recency(&self) -> Vec<&Note> {
        // The rank of each recent note, found in one go: no list reread for each note.
        let rank: std::collections::HashMap<&Path, usize> =
            self.recent.iter().enumerate().rev().map(|(i, p)| (p.as_path(), i)).collect();
        let mut notes: Vec<&Note> = self.notes.iter().collect();
        notes.sort_by_cached_key(|n| rank.get(n.path.as_path()).copied().unwrap_or(usize::MAX));
        notes
    }

    /// Gives icon `icon` to the note, file or folder `path`; `None` removes it.
    pub(super) fn set_icon(&mut self, path: PathBuf, icon: Option<&str>, cx: &mut Context<Self>) {
        self.change_icons(
            |icons| {
                match icon {
                    Some(icon) => icons.insert(path.clone(), icon.to_string()),
                    None => icons.remove(&path),
                };
                true
            },
            cx,
        );
    }

    /// Changes the icons as the vault has them now, and shows them. If the file cannot be written, it is said, and
    /// the change shows until the vault is looked at again.
    pub(super) fn change_icons(
        &mut self,
        act: impl Fn(&mut std::collections::HashMap<PathBuf, String>) -> bool,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = &self.vault else { return };
        self.indexing.icons += 1;
        match vault::change_icons(root, &act) {
            Ok(icons) => self.icons = icons,
            Err(e) => {
                if act(&mut self.icons) {
                    let what = tr("Icons not saved", "Icônes non enregistrées");
                    self.say(Tone::Failed, logic::lang::colon(what, logic::lang::io_reason(&e)), cx);
                }
            }
        }
        cx.notify();
    }

    /// Opens the system terminal in the vault, or says it found none.
    pub(super) fn open_terminal(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        if !terminal::open_terminal(&root) {
            let hint = tr(
                "No terminal found: name yours in $TERMINAL",
                "Aucun terminal trouvé : nommer le vôtre dans $TERMINAL",
            );
            self.say(Tone::Failed, hint, cx);
        }
    }

    /// Vault backup: asks where to put it.
    pub(super) fn choose_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Save the backup here", "Enregistrer la sauvegarde ici").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(dir) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.backup_to(dir, cx)).ok();
            }
        })
        .detach();
    }

    /// Writes into `dir`, in the background, the dated archive of the whole vault, then says where it is.
    pub(super) fn backup_to(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        self.flush(cx);
        self.say(Tone::Busy, tr("Backing up the vault…", "Sauvegarde du coffre…"), cx);
        let date = date_name(today());
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { backup::backup(&root, &dir, &date) }).await;
            this.update(cx, |this, cx| match done {
                Ok(to) => this.say(
                    Tone::Done,
                    format!("{} {}", tr("Backup saved:", "Sauvegarde enregistrée :"), to.display()),
                    cx,
                ),
                Err(e) => this.say(
                    Tone::Failed,
                    logic::lang::colon(tr("Backup failed", "Sauvegarde impossible"), logic::lang::io_reason(&e)),
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }

    /// Vault trash: the list of what it holds; Enter puts the chosen item back at
    /// the vault root, where the file watcher finds it.
    pub(super) fn open_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        let found = vault::trashed(&root);
        if found.is_empty() {
            return self.say(Tone::Info, tr("The trash is empty", "La corbeille est vide"), cx);
        }
        let origins = vault::origins(&root);
        let entry = |path: &PathBuf| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Entry {
                said: origins
                    .get(&name)
                    .and_then(|was| was.rsplit_once('/'))
                    .map_or_else(String::new, |(folder, _)| folder.into()),
                name,
                ..Entry::default()
            }
        };
        let entries = found.iter().map(entry).collect();
        let theme = self.theme;
        let palette = cx.new(|cx| {
            let label = tr("Restore from the trash", "Restaurer depuis la corbeille");
            Palette::choose_entries(label, entries, 0, None, theme, cx)
        });
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            if matches!(event, PaletteEvent::Preview(_)) {
                return;
            }
            let chosen = palette
                .read(cx)
                .chosen()
                .and_then(|i| found.get(i))
                .filter(|_| matches!(event, PaletteEvent::Submit(_)));
            match chosen
                .map(|path| vault::restore(&root, path).inspect(|to| crate::views::sheet::move_tables(path, to)))
            {
                Some(Ok(to)) => {
                    let back = vault::rel(&root, &to);
                    this.say(Tone::Done, format!("{} {back}", tr("Restored:", "Restauré :")), cx);
                    this.touched(&to);
                    this.files_changed(cx);
                }
                Some(Err(e)) => this.say(
                    Tone::Failed,
                    logic::lang::colon(tr("Not restored", "Restauration impossible"), logic::lang::io_reason(&e)),
                    cx,
                ),
                None => {}
            }
            this.palette = None;
            this.focus_pane(this.active, window, cx);
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    /// `Shell::notes` changes only in this file (`replace_notes`, `put_note`…), which keep the graph
    /// in step: nowhere else writes it or lends it out mutably.
    #[test]
    fn notes_are_written_only_in_the_library() {
        let writes = [
            "&mut self.notes",
            "self.notes =",
            "self.notes.push",
            "self.notes.insert",
            "self.notes.retain",
            "self.notes.sort",
            "self.notes.iter_mut",
            "self.notes.clear",
            "self.notes.extend",
            "self.notes.remove",
        ];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shell");
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "library.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for write in writes {
                assert!(
                    !text.contains(write),
                    "{} writes the index with `{write}`: go through library.rs",
                    path.display()
                );
            }
        }
    }
}
