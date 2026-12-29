//! The command palette as the shell opens it: notes, commands, outline, comments, places, questions.

use super::*;

impl Shell {
    /// Asks for a line of free text (a URL) in the palette, then passes it to `then`. `why` says under the field
    /// what it is for, when its label is not enough.
    pub(super) fn ask_text(
        &mut self,
        label: &'static str,
        why: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: fn(&mut Self, String, &mut Window, &mut Context<Self>),
    ) {
        let theme = self.theme;
        let palette = cx.new(|cx| {
            let prompt = Palette::prompt(label, "", theme, cx);
            match why {
                Some(why) => prompt.saying(why),
                None => prompt,
            }
        });
        cx.subscribe_in(&palette, window, move |this, _, event, window, cx| {
            this.palette = None;
            match this.vault {
                // What the pane shows: the keys given to the note would close the list or the table over it.
                Some(_) => this.focus_pane(this.active, window, cx),
                None => window.focus(&this.focus, cx),
            }
            if let PaletteEvent::Submit(text) = event
                && !text.trim().is_empty()
            {
                then(this, text.trim().to_string(), window, cx);
            }
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    /// Outline of the note: the list of its headings, the one of the current
    /// section preselected. The heading browsed shows as a preview, Enter leaves the cursor there,
    /// Escape puts it back where it was.
    pub(super) fn open_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let heads = markdown::headings(self.pane().editor.read(cx).text())
            .into_iter()
            .map(|(level, title, at)| (format!("{}{title}", "  ".repeat(level as usize - 1)), at))
            .collect();
        let none = tr("This note has no headings", "Cette note n'a pas de titres");
        self.open_places(tr("Outline", "Plan"), none, heads, window, cx)
    }

    /// The note's comments, in the same list as its outline: the commented text, then
    /// what is said about it.
    pub(super) fn open_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.comments_shut = false;
        let said = markdown::all_comments(self.pane().editor.read(cx).text())
            .into_iter()
            .map(|n| {
                let who = if n.noted.is_empty() {
                    n.scope.as_ref().map_or(String::new(), ToString::to_string)
                } else {
                    n.noted.to_string()
                };
                (if who.is_empty() { n.said.to_string() } else { format!("{who} — {}", n.said) }, n.at)
            })
            .collect();
        let none = tr("This note has no comments", "Cette note n'a pas de commentaires");
        self.open_places(tr("Comments", "Commentaires"), none, said, window, cx)
    }

    /// List of places in the note (label, byte), the one we are at preselected; with
    /// none, `none` says so.
    pub(super) fn open_places(
        &mut self,
        title: &str,
        none: &str,
        heads: Vec<(String, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.vault.is_none() {
            return;
        }
        if !self.pane().shows_note() {
            return self.say(Tone::Info, tr("Open a note first", "Ouvrez d'abord une note"), cx);
        }
        let before = self.pane().editor.read(cx).position();
        if heads.is_empty() {
            self.palette = None;
            self.say(Tone::Info, none, cx);
            window.focus(&self.pane().editor.focus_handle(cx), cx);
            return cx.notify();
        }
        let current = heads.iter().rposition(|(_, at)| *at <= before).unwrap_or(0);
        let (theme, options) = (self.theme, heads.iter().map(|(label, _)| label.clone()).collect());
        let palette = cx.new(|cx| Palette::choose(title, options, "", theme, cx).select(current));
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            let to = match event {
                PaletteEvent::Preview(_) | PaletteEvent::Submit(_) => {
                    palette.read(cx).chosen().and_then(|i| heads.get(i))
                }
                _ => None,
            };
            let (at, top) = to.map_or((before, false), |(_, at)| (*at, true));
            this.pane().editor.update(cx, |e, cx| e.jump(at, top, cx));
            if !matches!(event, PaletteEvent::Preview(_)) {
                this.palette = None;
                window.focus(&this.pane().editor.focus_handle(cx), cx);
            }
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    pub(super) fn show_palette(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        self.flush(cx);
        let now = std::time::SystemTime::now();
        let entries = self
            .by_recency()
            .into_iter()
            .map(|n| Entry {
                name: n.name.clone(),
                path: n.path.clone(),
                tags: n.tags.clone(),
                days: now.duration_since(n.mtime).ok().map(|age| age.as_secs() / 86_400),
                ..Entry::default()
            })
            // The vault's other files (tables, images, diagrams) are also found by their name.
            .chain(self.images.iter().map(|path| Entry {
                name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                path: path.clone(),
                ..Entry::default()
            }))
            .collect();
        let root = self.vault.clone().unwrap_or_default();
        let theme = self.theme;
        let updates = self.prefs.updates;
        let installable = self.update.as_ref().filter(|r| r.asset.is_some()).map(|r| r.version.clone());
        let lists = self.pane().shows_note() && !self.board_shown(cx);
        let swap = self.swapped_here() && self.indexing.index.is_some();
        let (commands, here) = self.palette_commands(window, cx);
        let context = self.here_group(cx).1;
        let dot = self.health_dot(cx).then(<crate::actions::VaultHealth as gpui::Action>::name_for_type);
        let palette = cx.new(|cx| {
            Palette::new(entries, query, theme, cx)
                .with_root(root)
                .with_updates(updates, installable)
                .with_lists(lists)
                .with_undo_swap(swap)
                .with_dot(dot)
                .with_commands(commands, here, context)
        });
        // A command chosen in the palette goes to what had input before it.
        let back = window.focused(cx);
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            if let PaletteEvent::Search(words) = event {
                return this.search_for_palette(words.clone(), cx);
            }
            this.palette = None;
            window.focus(&this.pane().editor.focus_handle(cx), cx);
            let aside = palette.read(cx).aside;
            if matches!(event, PaletteEvent::Open(_) | PaletteEvent::Create(_)) {
                this.nav.give_note_room();
            }
            match event {
                // An attachment opens in another app: no pane is made for it.
                PaletteEvent::Open(path) if aside && !vault::is_attachment(path) => this.open_aside(path, window, cx),
                PaletteEvent::Open(path) => this.open(path, window, cx),
                PaletteEvent::Create(name) => this.open_wiki(name, window, cx),
                PaletteEvent::Setting(setting) => this.choose_setting(*setting, window, cx),
                PaletteEvent::ToggleUpdates => this.toggle_updates(cx),
                PaletteEvent::CheckUpdate => this.check_now(cx),
                PaletteEvent::Template(TemplateAct::Save) => this.save_as_template(window, cx),
                PaletteEvent::Template(act) => this.open_templates(*act, window, cx),
                PaletteEvent::Run(name) => {
                    match &back {
                        Some(back) => window.focus(back, cx),
                        None => this.focus_pane(this.active, window, cx),
                    }
                    if let Ok(action) = cx.build_action(name, None) {
                        window.dispatch_action(action, cx);
                    }
                }
                PaletteEvent::Restyle(style) => {
                    window.focus(&this.pane().editor.focus_handle(cx), cx);
                    this.pane().editor.update(cx, |e, cx| e.restyle(*style, cx));
                }
                PaletteEvent::UndoSwap => this.undo_swap(cx),
                PaletteEvent::InstallUpdate => this.install_update(window, cx),
                // Closed without a choice: we get back what the pane showed, table or diagram included.
                PaletteEvent::Dismiss => this.focus_pane(this.active, window, cx),
                PaletteEvent::Search(_)
                | PaletteEvent::Submit(_)
                | PaletteEvent::Preview(_)
                | PaletteEvent::Remove(_)
                | PaletteEvent::Shift(..) => {}
            }
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        if !query.starts_with(['>', '#']) && !query.is_empty() {
            self.search_for_palette(query.trim().to_lowercase(), cx);
        }
        cx.notify();
    }

    /// The catalogue commands the view can do, with their keys, the view's own first
    /// (how many: the second number). Those it cannot do are not offered.
    pub(super) fn palette_commands(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Vec<commands::Command>, usize) {
        use commands::Group;
        let available: std::collections::HashSet<&str> =
            window.available_actions(cx).iter().map(|action| action.name()).collect();
        let here = self.here_group(cx).0;
        let list = command_table::specs()
            .into_iter()
            .filter(|spec| available.contains(spec.action) && !self.idle(spec.action))
            // Gestures of a block, a table or a diagram only count there: elsewhere, they would do nothing.
            .filter(|spec| {
                !matches!(spec.group, Some(Group::Block | Group::Table | Group::Diagram)) || spec.group == here
            })
            .filter_map(|spec| {
                let keys = keys::of(cx, cx.build_action(spec.action, None).ok()?.as_ref());
                Some(commands::Command {
                    action: spec.action,
                    label: spec.label?,
                    icon: spec.icon,
                    group: spec.group?,
                    keys,
                    pinned: spec.pinned,
                    also: spec.also,
                })
            })
            .collect();
        commands::arrange(list, here)
    }

    /// The command would do nothing here: it acts on the file shown and there is none, or on a note and the pane
    /// shows something else.
    fn idle(&self, action: &str) -> bool {
        use crate::actions::*;
        use gpui::Action as _;
        let is = |names: &[&str]| names.contains(&action);
        let pane = self.pane();
        self.file_shown().is_none()
            && is(&[
                RenameFile::name_for_type(),
                TrashFile::name_for_type(),
                nav::OpenAside::name_for_type(),
                nav::SetIcon::name_for_type(),
                nav::ShowFolder::name_for_type(),
                nav::CopyLink::name_for_type(),
                nav::CopyPath::name_for_type(),
                nav::CopyRelative::name_for_type(),
                nav::Reveal::name_for_type(),
                nav::MoveTo::name_for_type(),
            ])
            || !pane.shows_note()
                && is(&[
                    Outline::name_for_type(),
                    ShowComments::name_for_type(),
                    AddProperty::name_for_type(),
                    ToggleProperties::name_for_type(),
                    SplitNote::name_for_type(),
                    MergeNote::name_for_type(),
                    CopyAll::name_for_type(),
                    ExportPdf::name_for_type(),
                ])
    }

    /// The command palette (F10, or the rail's first button): the palette, only the commands.
    pub(super) fn open_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            return;
        }
        self.show_palette(">", window, cx)
    }
}
