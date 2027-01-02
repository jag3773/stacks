use super::*;
use platform::config;
use store::keep::Seen;

const TRIES: usize = 5;

pub(super) const SAVE_DELAY: Duration = Duration::from_millis(400);

impl Shell {
    pub(super) fn copy_all(&mut self, block: bool, cx: &mut Context<Self>) {
        if self.pane().file().is_some() || !self.pane().page() || self.pane().listed() || self.pane().figure().is_some()
        {
            return;
        }
        let editor = self.pane().editor.read(cx);
        let code = editor.code_at_cursor().filter(|_| block);
        let text = code.unwrap_or(editor.text()).to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::ui::widgets::FLASH).await;
            this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn follow_alone(&self, path: &Path, cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        let alone = move |cx: &App| {
            let Some(shell) = shell.upgrade() else { return Vec::new() };
            let files = shell.read(cx).panes.iter().filter_map(Pane::file);
            files.filter(|file| matches!(file.kind, FileKind::Image)).map(|file| file.path.clone()).collect()
        };
        crate::ui::pictures::seen_alone(path, alone, cx);
    }

    pub(super) fn load_note(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        if let Some(other) = self.pane_showing(path).filter(|other| *other != self.active) {
            if !self.pane().peek {
                self.active = other;
                if self.pane().path.as_deref() == Some(path) {
                    self.set_file(None, cx);
                    self.pane_mut().drop_pages();
                }
                self.grab = true;
                cx.notify();
            }
            return false;
        }
        self.pane_mut().drop_pages();
        if vault::is_attachment(path) {
            #[cfg(test)]
            self.opened.push(path.to_path_buf());
            #[cfg(not(test))]
            cx.open_with_system(path);
            return false;
        }
        if vault::is_table(path) {
            return self.open_table(path, cx);
        }
        if vault::is_base(path) {
            return self.open_base(path, cx);
        }
        if vault::is_image(path) {
            let svg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
            let open = self.pane().file().filter(|file| file.path == path).map(|file| file.kind.clone());
            let theme = self.theme;
            let kind = match open {
                _ if !svg => {
                    self.follow_alone(path, cx);
                    FileKind::Image
                }
                Some(FileKind::Drawing(canvas)) => FileKind::Drawing(canvas),
                open => {
                    let text = fs::read_to_string(path).ok();
                    match text.as_deref().and_then(Diagram::from_svg) {
                        Some(diagram) => {
                            let seen = Seen::new(text.as_deref().unwrap_or_default().as_bytes());
                            let canvas = cx.new(|cx| Canvas::new(diagram, seen, theme, cx));
                            cx.subscribe(&canvas, Self::on_canvas_event).detach();
                            FileKind::Drawing(canvas)
                        }
                        None => match open {
                            Some(FileKind::Svg(viewer)) => FileKind::Svg(viewer),
                            _ => {
                                if text.as_deref().is_some_and(Diagram::newer) {
                                    let notice = tr(
                                        "Made by a newer Stacks: shown read-only",
                                        "Fait par un Stacks plus récent : en lecture seule",
                                    );
                                    self.say(Tone::Info, notice, cx);
                                }
                                let source = viewer::Source::File(path.to_path_buf(), None);
                                FileKind::Svg(cx.new(|cx| viewer::Viewer::new(source, theme, cx)))
                            }
                        },
                    }
                }
            };
            self.set_file(Some(FileView { path: path.to_path_buf(), kind }), cx);
            cx.notify();
            return false;
        }
        if !self.leave(cx) {
            return false;
        }
        self.set_file(None, cx);
        cx.notify();
        let path = &self.whereabouts(path);
        match fs::read_to_string(path) {
            Ok(text) => {
                self.pane_mut().synced = vault::stem(path) == vault::title_of(&text);
                self.pane_mut().fresh = false;
                (self.pane_mut().unsettled, self.pane_mut().followed) = (false, text.clone());
                let same = self.pane_mut().path.as_deref() == Some(path);
                self.pane_mut().board.reloaded(same, kanban::is_board(&text));
                self.pane_mut().path = Some(path.to_path_buf());
                self.pane_mut().base = text.clone();
                self.calm();
                let cursor = markdown::body_start(&text);
                self.pane().editor.update(cx, |e, cx| match same {
                    true => e.reread(text, cursor, cx),
                    false => e.load(text, cursor, cx),
                });
                self.push_dirs(cx);
                if !same {
                    self.nav.reveal(path);
                }
                true
            }
            Err(e) => {
                let what = tr("Cannot open", "Impossible d'ouvrir");
                self.say(
                    Tone::Failed,
                    logic::lang::colon(format!("{what} {}", path.display()), logic::lang::io_reason(&e)),
                    cx,
                );
                false
            }
        }
    }

    pub(super) fn open_note(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.pane_mut().peek = false;
        if self.load_note(path, cx) {
            self.pane_mut().preview = false;
            self.touch(path);
        }
    }

    pub(super) fn preview_note(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.pane_showing(path) {
            self.active = tab;
            self.show_active(cx);
            self.pane_mut().peek = true;
            return cx.notify();
        }
        let group = self.group();
        match self.groups[group].tabs.iter().copied().find(|&tab| self.panes[tab].preview) {
            Some(tab) => {
                self.active = tab;
                self.show_active(cx);
            }
            None => self.fresh_tab(window, cx),
        }
        self.pane_mut().peek = true;
        if self.pane().path.as_deref() == Some(path) {
            if self.pane().file().is_some() {
                self.set_file(None, cx);
                cx.notify();
            }
        } else if self.load_note(path, cx) {
            self.pane_mut().preview = true;
        }
    }

    pub(super) fn keep_preview(&mut self) {
        self.pane_mut().peek = false;
        if std::mem::take(&mut self.pane_mut().preview)
            && let Some(path) = self.pane().path.clone()
        {
            self.touch(&path);
        }
    }

    pub(super) fn new_note_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_note_in(self.new_note_dir().or_else(|| self.nav.target_dir()), window, cx);
    }

    pub(super) fn new_note_in(&mut self, dir: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        self.fresh_tab(window, cx);
        self.new_note(String::new(), cx);
        self.pane_mut().new_dir = dir;
        self.nav.give_note_room();
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        self.settle_nav(window, cx);
    }

    pub(super) fn new_note(&mut self, text: String, cx: &mut Context<Self>) {
        self.new_note_at(text, None, cx);
    }

    pub(super) fn new_note_at(&mut self, text: String, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        self.pane_mut().peek = false;
        if !self.leave(cx) {
            return;
        }
        self.pane_mut().drop_pages();
        self.set_file(None, cx);
        self.pane_mut().path = None;
        (self.pane_mut().unsettled, self.pane_mut().followed) = (false, text.clone());
        self.pane_mut().synced = true;
        self.pane_mut().preview = false;
        self.pane_mut().new_dir = dir;
        self.pane_mut().fresh = true;
        self.pane_mut().dirty = !text.is_empty();
        self.pane_mut().board.reloaded(false, kanban::is_board(&text));
        let cursor = text.len();
        self.pane().editor.update(cx, |e, cx| e.load(text, cursor, cx));
        self.push_dirs(cx);
        self.flush(cx);
        cx.notify();
    }

    pub(super) fn leave(&mut self, cx: &mut Context<Self>) -> bool {
        self.mark_place(cx);
        self.keep_card(cx);
        if !self.flush_one(cx) {
            return false;
        }
        self.flush(cx);
        self.settle_title(false, cx);
        self.drop_if_empty(cx);
        true
    }

    pub(super) fn drop_if_empty(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.pane_mut().fresh) || !self.pane_mut().editor.read(cx).text().trim().is_empty() {
            return;
        }
        let Some(path) = self.pane().path.clone() else {
            return;
        };
        if vault::remove_if_empty(&path) {
            self.forget_notes(|p| *p == path);
            self.recent.retain(|p| *p != path);
            if let Some(root) = &self.vault {
                config::save_config(root, &self.recent);
            }
            self.history.remove(&path);
            self.pane_mut().path = None;
            self.index_changed(cx);
        }
    }

    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.pane().path.clone() {
            let (preview, page) = (self.pane_mut().preview, self.pane_mut().take_page());
            let old = self.pane().editor.read(cx).text().to_string();
            let (at, scroll) = self.pane().editor.read(cx).view();
            let field = self.pane_mut().board.take_field();
            if self.load_note(&path, cx) {
                self.pane().editor.update(cx, |e, cx| {
                    let at = logic::merge::follow(&old, e.text(), at);
                    e.set_view(at, scroll, cx);
                });
            }
            self.follow_field(field, &old, cx);
            self.pane_mut().preview = preview;
            if let Some(page) = page {
                self.pane_mut().set_cover(page);
            }
        }
    }

    pub(super) fn flush(&mut self, cx: &mut Context<Self>) {
        self.each_pane(|this| {
            this.flush_one(cx);
        });
        for pane in &self.panes {
            pane.editor.update(cx, |e, cx| e.refresh_embeds(cx));
        }
    }

    fn take_outside(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let disk = match fs::read_to_string(path) {
            Ok(disk) => disk,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(e) => {
                let what = tr(
                    "Not saved, the file changed elsewhere and can no longer be read:",
                    "Non enregistrée, le fichier a changé ailleurs et n'est plus lisible :",
                );
                let name = vault::stem(path);
                self.say(
                    Tone::Failed,
                    logic::lang::colon(format!("{what} {}", logic::lang::quoted(name)), logic::lang::io_reason(&e)),
                    cx,
                );
                return false;
            }
        };
        if disk == self.pane().base {
            return true;
        }
        let ours = self.pane().editor.read(cx).text().to_string();
        if disk != ours {
            match logic::merge::onto(&self.pane().base, &ours, &disk) {
                Some(edits) => {
                    self.pane().editor.update(cx, |e, cx| e.absorb(&edits, cx));
                    let field = self.pane_mut().board.take_field();
                    self.follow_field(field, &ours, cx);
                }
                None => {
                    let date = date_name(today());
                    let copy = git::free_conflict_path(path, &date, "");
                    if let Err(e) = vault::write(&copy, &disk) {
                        let what = tr(
                            "Changed here and elsewhere, and the other version could not be kept:",
                            "Modifiée ici et ailleurs, et l'autre version n'a pas pu être gardée :",
                        );
                        self.say(
                            Tone::Failed,
                            logic::lang::colon(
                                format!("{what} {}", logic::lang::quoted(path.display())),
                                logic::lang::io_reason(&e),
                            ),
                            cx,
                        );
                        return false;
                    }
                    let what = tr(
                        "Changed here and elsewhere on the same lines: the other version is in",
                        "Modifiée ici et ailleurs sur les mêmes lignes : l'autre version est dans",
                    );
                    self.say(Tone::Info, format!("{what} {}", vault::stem(&copy)), cx);
                }
            }
        }
        self.pane_mut().base = disk;
        true
    }

    fn linked(&self, path: &Path, content: &str) -> bool {
        let stem = vault::stem(path);
        let key = logic::note::NoteKey::of(&stem);
        stem != vault::title_of(content) && self.notes.iter().any(|n| n.path != path && n.links.contains(&key))
    }

    pub(super) fn flush_one(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.flush_sheet(cx) || !self.flush_canvas(cx) {
            return false;
        }
        let Some(root) = self.vault.clone() else {
            return !self.pane().dirty;
        };
        if !self.pane().dirty {
            return true;
        }
        let index = self.indexing.index.clone();
        let index = index.filter(|_| !self.moving.is_empty() || self.library_may_rename());
        let _held = index.as_ref().map(|index| index.hold());
        let current = self.pane().path.as_deref().map(|path| self.whereabouts(path));
        let mut tries = 0;
        let (content, saved) = loop {
            if let Some(path) = &current
                && !self.take_outside(path, cx)
            {
                self.pane_mut().stuck = self.pane().dirty;
                return false;
            }
            let content = self.pane().editor.read(cx).text().to_string();
            if self.pane().path.is_none() && content.trim().is_empty() {
                self.pane_mut().dirty = false;
                return true;
            }
            let named = current.as_ref().is_none_or(|path| {
                self.pane().fresh && self.pane().synced && self.moving.is_empty() && !self.linked(path, &content)
            });
            let dir = self.pane().new_dir.as_deref().unwrap_or(&root);
            let was = current.as_ref().filter(|path| path.exists()).map(|_| self.pane().base.as_str());
            match vault::save(dir, current.as_deref(), was, named, &content) {
                Ok(None) if tries < TRIES => tries += 1,
                Ok(None) => {
                    let why = tr("it keeps changing on the disk", "le fichier change sans cesse sur le disque");
                    break (content, Err(std::io::Error::other(why)));
                }
                Ok(Some(path)) => break (content, Ok(path)),
                Err(e) => break (content, Err(e)),
            }
        };
        match saved {
            Ok(path) => {
                self.pane_mut().dirty = false;
                let opened = std::mem::take(&mut self.pane_mut().preview);
                self.pane_mut().unsettled = self.pane().followed != content;
                self.pane_mut().base = content.clone();
                self.calm();
                let old = self.pane().path.clone();
                let fresh = Note::from_text(
                    vault::stem(&path),
                    path.clone(),
                    SystemTime::now(),
                    Arc::from(content),
                    vault::in_templates(&root, &path),
                );
                self.put_note(old.as_ref(), fresh);
                if old.as_ref() != Some(&path) {
                    if let Some(old) = &old {
                        self.change_icons(|icons| vault::move_icons(icons, old, &path), cx);
                        self.history.rename(old, &path);
                    }
                    self.recent.retain(|p| Some(p) != old.as_ref());
                    self.touch(&path);
                    self.nav.reveal(&path);
                    self.pane_mut().path = Some(path.clone());
                    self.push_names(cx);
                    self.push_dirs(cx);
                }
                if opened {
                    self.touch(&path);
                }
                self.refresh_graph(cx);
            }
            Err(e) => {
                let name = self.pane().path.as_deref().map_or_else(|| vault::title_of(&content), vault::stem);
                self.say(
                    Tone::Failed,
                    logic::lang::colon(
                        format!("{} {}", tr("Note not saved", "Note non enregistrée"), logic::lang::quoted(name)),
                        logic::lang::io_reason(&e),
                    ),
                    cx,
                )
            }
        }
        self.pane_mut().stuck = self.pane().dirty;
        cx.notify();
        !self.pane().dirty
    }

    pub(super) fn on_editor_event(
        &mut self,
        editor: &Entity<Editor>,
        event: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pane) = self.panes.iter().position(|pane| pane.editor == *editor) else { return };
        if let EditorEvent::Aim(aimed) = event {
            return self.in_pane(pane, |this| this.aim_glance(aimed.clone(), window, cx));
        }
        if !matches!(event, EditorEvent::Changed) {
            self.active = pane;
        }
        match event {
            EditorEvent::Changed => {
                let saved = self.in_pane(pane, |this| {
                    let text = this.pane().editor.read(cx).text();
                    let saved = !this.pane().dirty && this.pane().path.is_some() && text == this.pane().base;
                    let board = kanban::is_board(text);
                    this.pane_mut().board.typed(board);
                    if saved {
                        if !this.pane().preview {
                            this.pane_mut().peek = false;
                        }
                        return true;
                    }
                    this.keep_preview();
                    this.pane_mut().dirty = true;
                    this.pane_mut().stuck = false;
                    false
                });
                if saved {
                    return;
                }
                self.in_pane(pane, |this| this.offer_sources(window, cx));
                self.save_gen += 1;
                let generation = self.save_gen;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SAVE_DELAY).await;
                    this.update(cx, |this, cx| {
                        if this.save_gen == generation {
                            this.flush(cx);
                        }
                    })
                    .ok();
                })
                .detach();
            }
            EditorEvent::Open(link) => self.follow(link, window, cx),
            EditorEvent::OpenAside(link) => match link {
                Link::Wiki(name) | Link::File(name) => match self.wiki_path(name) {
                    Some(path) => self.open_aside(&path, window, cx),
                    None => self.follow(link, window, cx),
                },
                _ => self.follow(link, window, cx),
            },
            EditorEvent::OpenAt(target, aside) => self.open_at(target, *aside, window, cx),
            EditorEvent::Aim(_) => {}
            EditorEvent::Swap(swap) => self.replace_in_vault(swap.clone(), window, cx),
            EditorEvent::Menu(at, link, commented, keys) => {
                let menu = nav::Menu::in_text(*at, link.clone(), *commented);
                self.show_menu(if *keys { menu.by_keys() } else { menu }, window, cx);
            }
            EditorEvent::BlockMenu(at) => {
                self.show_menu(nav::Menu::on_block(*at), window, cx);
            }
            EditorEvent::View(source) => self.show_figure(source.clone(), window, cx),
            EditorEvent::Locate(source) => self.locate_source(source, window, cx),
            EditorEvent::Ex { save, close } => self.run_ex(*save, *close, window, cx),
            EditorEvent::Failed(message) => self.say(Tone::Failed, message.clone(), cx),
            EditorEvent::Hint(why) => self.say(Tone::Info, *why, cx),
            EditorEvent::PasteFiles(paths, at) => {
                let version = editor.read(cx).revision();
                self.drop_paths(paths.clone(), Aim::Note { pane, at: *at, version }, cx);
            }
        }
    }

    pub(super) fn follow(&mut self, link: &Link, window: &mut Window, cx: &mut Context<Self>) {
        match link {
            Link::Url(url) => cx.open_url(url),
            Link::Tag(tag) => self.show_palette(&format!("#{tag}"), window, cx),
            Link::Wiki(name) | Link::File(name) if name.contains('#') => {
                if let Some(target) = embed::link_target(name) {
                    self.open_at(&target, false, window, cx);
                }
            }
            Link::Wiki(name) | Link::File(name) if self.wiki_path(name).is_none() && self.wiki_file(name).is_none() => {
                match self.wiki_dir(name) {
                    Some(dir) => self.open_listing(dir, window, cx),
                    None => self.open_wiki(name, window, cx),
                }
            }
            Link::Wiki(name) | Link::File(name) => self.open_wiki(name, window, cx),
        }
    }

    pub(super) fn open_at(&mut self, target: &embed::Target, aside: bool, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.wiki_path(&target.note);
        match (aside, note.clone()) {
            _ if target.note.is_empty() => {}
            (true, Some(path)) => self.open_aside(&path, window, cx),
            (_, None) if self.wiki_file(&target.note).is_none() => return self.open_wiki(&target.note, window, cx),
            _ => self.open_wiki(&target.note, window, cx),
        }
        let anchor = target.anchor.clone();
        let at = self.pane().editor.read(cx).text();
        let at = embed::position(at, &anchor).filter(|_| anchor != embed::Anchor::Whole);
        if let Some(at) = at {
            return self.pane().editor.update(cx, |e, cx| e.jump(at, true, cx));
        }
        if target.note.is_empty() || (note.is_some() && note == self.pane().path) {
            let gone = match anchor {
                embed::Anchor::Whole => return,
                embed::Anchor::Heading(name) => (tr("No heading", "Pas de titre"), logic::lang::quoted(name)),
                embed::Anchor::Block(id) => (tr("No block", "Pas de bloc"), logic::lang::quoted(format!("^{id}"))),
            };
            self.say(Tone::Info, format!("{} {} {}", gone.0, gone.1, tr("in this note", "dans cette note")), cx);
        }
    }

    pub(super) fn wiki_file(&self, name: &str) -> Option<PathBuf> {
        let wanted = name.rsplit('/').next().unwrap_or_default().to_lowercase();
        self.images
            .iter()
            .find(|path| path.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == wanted))
            .cloned()
    }

    pub(super) fn wiki_dir(&self, name: &str) -> Option<PathBuf> {
        let (root, wanted) = (self.vault.as_ref()?, name.to_lowercase());
        self.dirs
            .iter()
            .find(|dir| {
                !vault::in_templates(root, &dir.join("x"))
                    && dir.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == wanted)
            })
            .cloned()
    }

    pub(super) fn open_today(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_daily(today(), window, cx);
    }

    pub(super) fn wiki_path(&self, name: &str) -> Option<PathBuf> {
        logic::wiki::resolve_from(&self.notes, name, self.pane().path.as_deref(), |n| self.is_template(n))
            .map(|note| note.path.clone())
    }

    pub(super) fn open_wiki(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.wiki_path(name).or_else(|| self.wiki_file(name)) {
            Some(path) => self.open(&path, window, cx),
            None => self.create_missing(name, window, cx),
        }
    }
}
