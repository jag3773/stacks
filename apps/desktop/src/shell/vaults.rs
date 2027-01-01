use crate::ui::theme::highlight_tint;
use logic::{
    layouts,
    vaults::{self, COLORS, Known, Session},
};

use super::*;

fn color_names() -> [&'static str; COLORS] {
    [tr("Yellow", "Jaune"), tr("Green", "Vert"), tr("Blue", "Bleu"), tr("Pink", "Rose"), tr("Purple", "Violet")]
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Shell {
    pub(super) fn known_vault(&self) -> Option<&Known> {
        let root = self.vault.as_ref()?;
        self.vaults.iter().find(|k| k.path == *root)
    }

    fn save_vaults(&self) {
        config::keep(config::File::Vaults, &vaults::write(&self.vaults));
    }

    pub(super) fn remember_vault(&mut self, root: &Path) {
        vaults::remember(&mut self.vaults, root, now());
        self.save_vaults();
    }

    pub(super) fn count_notes(&mut self) {
        let count = self.notes.iter().filter(|n| !self.is_template(n)).count();
        let Some(root) = self.vault.clone() else { return };
        if let Some(known) = self.vaults.iter_mut().find(|k| k.path == root)
            && known.notes != Some(count)
        {
            known.notes = Some(count);
            self.save_vaults();
        }
    }

    pub(super) fn switch_to(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.as_ref() == Some(&root) {
            return;
        }
        if self.syncing {
            return self.say(
                Tone::Info,
                tr(
                    "The vault is syncing: switch once it is done",
                    "Le coffre se synchronise : changez une fois terminé",
                ),
                cx,
            );
        }
        if self.library.jobs.must_end_first() {
            return self.say(
                Tone::Info,
                tr(
                    "The library is changing files of this vault: switch once it is done",
                    "La bibliothèque modifie des fichiers de ce coffre : changez une fois terminé",
                ),
                cx,
            );
        }
        if !self.may_close_window(window, cx) {
            return;
        }
        self.keep_session(cx);
        self.set_vault(root.clone(), window, cx);
        if self.vault.as_ref() == Some(&root) {
            self.sync_broken = false;
            (self.settings.synced, self.settings.remote) = (None, None);
            self.bring_back(&root, window, cx);
        }
    }

    fn keep_session(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        self.count_notes();
        let Some(id) = self.known_vault().map(|k| k.id) else { return };
        let session = Session { panel: self.nav.line(), recent: self.recent.clone(), panes: self.panes_state() };
        config::keep(config::File::Session(id), &vaults::write_session(&session));
        self.histories.insert(root, std::mem::take(&mut self.history));
        cx.notify();
    }

    fn bring_back(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.history = self.histories.remove(root).unwrap_or_default();
        let Some(id) = self.known_vault().map(|k| k.id) else { return };
        let text = config::load(config::File::Session(id));
        if text.is_empty() {
            return;
        }
        let session = vaults::read_session(&text);
        if !session.panel.is_empty() {
            self.nav.restore(&session.panel);
            self.settle_nav(window, cx);
        }
        let (tree, saved) = read_panes(&session.panes);
        self.restore_panes(tree, saved, session.panes.starts_with("v3 "), root, window, cx);
        self.recent = session.recent.into_iter().filter(|p| p.starts_with(root) && p.is_file()).collect();
        config::save_config(root, &self.recent);
        self.panes_saved = self.panes_state();
        config::keep(config::File::Panes, &self.panes_saved);
        cx.notify();
    }

    pub(super) fn open_vaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return self.choose_vault(window, cx);
        }
        self.show_vaults(None, window, cx);
    }

    fn show_vaults(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let current =
            at.unwrap_or_else(|| self.vaults.iter().position(|k| Some(&k.path) == self.vault.as_ref()).unwrap_or(0));
        let entries = self.vault_entries();
        let theme = self.theme;
        let label = tr("Switch to the vault…", "Passer au coffre…");
        let removes = tr("take off the list (the folder stays)", "retirer de la liste (le dossier reste)");
        let palette = cx.new(|cx| Palette::choose_entries(label, entries, current, Some(removes), theme, cx));
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            let chosen = palette.read(cx).chosen();
            match event {
                PaletteEvent::Preview(_) => return,
                PaletteEvent::Remove(at) => return this.forget_vault(*at, window, cx),
                PaletteEvent::Shift(at, up) => return this.shift_vault(*at, *up, window, cx),
                _ => {}
            }
            this.palette = None;
            this.focus_pane(this.active, window, cx);
            if let (PaletteEvent::Submit(_), Some(at)) = (event, chosen) {
                match this.vaults.get(at).map(|k| k.path.clone()) {
                    Some(path) if path.is_dir() => this.switch_to(path, window, cx),
                    Some(_) => this.find_vault(at, window, cx),
                    None => this.choose_vault(window, cx),
                }
            }
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    fn vault_entries(&self) -> Vec<Entry> {
        let now = now();
        let mut entries: Vec<Entry> = self
            .vaults
            .iter()
            .map(|k| {
                let here = Some(&k.path) == self.vault.as_ref();
                let gone = !here && !k.path.is_dir();
                let notes =
                    k.notes.map(|n| format!("{} {}", logic::lang::number(n), if n == 1 { "note" } else { "notes" }));
                let said = match (here, gone) {
                    (_, true) => tr("not found: Enter to find it", "introuvable : Entrée").to_string(),
                    (true, _) => [Some(tr("open", "ouvert").to_string()), notes]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · "),
                    _ => notes.unwrap_or_default(),
                };
                let days = (k.used > 0).then(|| now.saturating_sub(k.used) / 86_400);
                let name = if here { format!("● {}", k.label()) } else { k.label() };
                Entry { name, path: k.path.clone(), days, said, faded: gone, ..Entry::default() }
            })
            .collect();
        entries.push(Entry {
            name: tr("Open another folder…", "Ouvrir un autre dossier…").to_string(),
            said: tr("a vault not in the list", "un coffre absent de la liste").to_string(),
            ..Entry::default()
        });
        entries
    }

    fn forget_vault(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(known) = self.vaults.get(at).cloned() else { return };
        if Some(&known.path) == self.vault.as_ref() {
            return self.say(
                Tone::Info,
                tr("The open vault stays in the list", "Le coffre ouvert reste dans la liste"),
                cx,
            );
        }
        self.vaults.remove(at);
        self.save_vaults();
        config::forget(config::File::Session(known.id));
        config::forget(config::File::Layouts(known.id));
        self.histories.remove(&known.path);
        self.say(
            Tone::Done,
            format!(
                "{} {} ({})",
                tr("Taken off the list:", "Retiré de la liste :"),
                logic::lang::quoted(known.label()),
                tr("its folder is untouched", "son dossier est intact")
            ),
            cx,
        );
        self.reopen_vaults(at.min(self.vaults.len().saturating_sub(1)), window, cx);
    }

    fn shift_vault(&mut self, at: usize, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        if vaults::shift(&mut self.vaults, at, up) {
            self.save_vaults();
            self.reopen_vaults(if up { at - 1 } else { at + 1 }, window, cx);
        }
    }

    fn reopen_vaults(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.show_vaults(Some(at), window, cx);
    }

    fn find_vault(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("This is the vault", "C'est ce coffre").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(root) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| this.found_vault(at, root, window, cx)).ok();
            }
        })
        .detach();
    }

    pub(super) fn found_vault(&mut self, at: usize, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.vaults.iter().all(|k| k.path != root)
            && let Some(known) = self.vaults.get_mut(at)
        {
            let old = std::mem::replace(&mut known.path, root.clone());
            let text = config::load(config::File::Session(known.id));
            if !text.is_empty() {
                let session = vaults::relocate(vaults::read_session(&text), &old, &root);
                config::keep(config::File::Session(known.id), &vaults::write_session(&session));
            }
            let named = config::load(config::File::Layouts(known.id));
            if !named.is_empty() {
                let named = layouts::moved(layouts::read(&named), &old, &root);
                config::keep(config::File::Layouts(known.id), &layouts::write(&named));
            }
            self.save_vaults();
        }
        self.switch_to(root, window, cx);
    }

    pub(super) fn name_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(known) = self.known_vault() else { return };
        let current = known.name.clone().unwrap_or_default();
        let theme = self.theme;
        let label = tr("Name of this vault (empty: the folder's)", "Nom de ce coffre (vide : celui du dossier)");
        let prompt = cx.new(|cx| Palette::prompt(label, &current, theme, cx));
        cx.subscribe_in(&prompt, window, |this, _, event, window, cx| {
            this.palette = None;
            this.focus_pane(this.active, window, cx);
            if let PaletteEvent::Submit(name) = event
                && let Some(root) = this.vault.clone()
                && let Some(known) = this.vaults.iter_mut().find(|k| k.path == root)
            {
                known.name = Some(name.replace(['\t', '\n', '\r'], " ").trim().to_string()).filter(|n| !n.is_empty());
                this.save_vaults();
            }
            cx.notify();
        })
        .detach();
        window.focus(&prompt.focus_handle(cx), cx);
        self.palette = Some(prompt);
        cx.notify();
    }

    pub(super) fn color_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(known) = self.known_vault() else { return };
        let before = known.color;
        let none = tr("No colour", "Aucune couleur");
        let options: Vec<String> =
            std::iter::once(none.to_string()).chain(color_names().iter().map(|n| n.to_string())).collect();
        let current = before.map_or(none.to_string(), |c| color_names()[c].to_string());
        let theme = self.theme;
        let palette = cx.new(|cx| {
            Palette::choose(tr("Colour of this vault", "Couleur de ce coffre"), options, &current, theme, cx)
        });
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            let picked = palette.read(cx).chosen().map(|i| i.checked_sub(1));
            let color = match event {
                PaletteEvent::Preview(_) | PaletteEvent::Submit(_) => picked.unwrap_or(before),
                _ => before,
            };
            if let Some(root) = this.vault.clone()
                && let Some(known) = this.vaults.iter_mut().find(|k| k.path == root)
            {
                known.color = color;
            }
            if !matches!(event, PaletteEvent::Preview(_)) {
                this.save_vaults();
                this.palette = None;
                this.focus_pane(this.active, window, cx);
            }
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    pub(super) fn vault_band(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let slot = div()
            .id("vault-band-slot")
            .debug_selector(|| "vault-band-slot".into())
            .flex_none()
            .w(t.px(22.))
            .h(t.px(4.))
            .mb_1();
        let Some((known, color)) = self.known_vault().and_then(|k| Some((k, k.color?))) else {
            return slot;
        };
        let tip = crate::ui::widgets::tip(known.label(), keys::of(cx, &OpenVault), t);
        slot.child(
            div()
                .id("vault-band")
                .debug_selector(|| "vault-band".into())
                .size_full()
                .rounded(t.small())
                .bg(highlight_tint(color))
                .cursor_pointer()
                .tooltip(tip)
                .on_click(cx.listener(|this, _, window, cx| this.open_vaults(window, cx))),
        )
    }

    pub(super) fn other_vaults(&self) -> Vec<Known> {
        self.vaults.iter().filter(|k| Some(&k.path) != self.lost.as_ref() && k.path.is_dir()).cloned().collect()
    }
}
