//! The devices of a synced vault and its files to look at, as lists in the palette: what the settings show with buttons,
//! for the keyboard.

use logic::lang::colon;

use super::{sync_page::SyncRow, *};

/// What a row of the files says, and the file it opens.
pub(super) struct Look {
    pub(super) text: String,
    pub(super) file: Option<PathBuf>,
}

impl Shell {
    /// Conflict copies, the newest first, then what could not be synced.
    pub(super) fn looks(&self) -> Vec<Look> {
        let (Some(status), Some(root)) = (&self.stacks.status, &self.vault) else { return Vec::new() };
        let file = |path: &logic::path::VaultPath| Some(root.join(path.as_str()));
        let conflicts = status
            .conflicts
            .iter()
            .rev()
            .map(|copy| Look { text: colon(tr("Conflict copy", "Copie de conflit"), copy), file: file(copy) });
        let problems = status.problems.iter().map(|p| Look { text: colon(&p.path, &p.why), file: file(&p.path) });
        let skipped = status.skipped.iter().map(|what| Look { text: what.clone(), file: None });
        conflicts.chain(problems).chain(skipped).collect()
    }

    pub(super) fn open_look(&mut self, file: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match file.exists() {
            true => self.open_from_nav(file, window, cx),
            false => self.say(Tone::Info, tr("This file is no longer there", "Ce fichier n'est plus là"), cx),
        }
    }

    /// The devices as a list for the keyboard: the chosen one is taken off, after a question; the
    /// lines after them add one, and change the access key.
    pub(super) fn list_devices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let others: Vec<_> =
            self.stacks.devices.iter().flatten().filter(|(_, me)| !me).map(|(device, _)| device.clone()).collect();
        let all = self.stacks.devices.as_deref().unwrap_or_default();
        let mut names: Vec<String> = others
            .iter()
            .map(|device| colon(tr("Take off", "Retirer"), sync_state::device_label(device, all)))
            .collect();
        names.push(tr("Add a device…", "Ajouter un appareil…").into());
        names.extend(self.has_access().then(|| sync_access::change().into()));
        let label = tr("Devices of the vault", "Appareils du coffre");
        self.choose_one(label, names, window, cx, move |this, at, window, cx| match others.get(at) {
            Some(device) => this.ask_take_off(device.clone(), window, cx),
            None if at == others.len() => this.add_device(window, cx),
            None => this.change_access(window, cx),
        });
    }

    pub(super) fn list_looks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (names, files): (Vec<_>, Vec<_>) =
            self.looks().into_iter().filter_map(|look| Some((look.text, look.file?))).unzip();
        if files.is_empty() {
            return;
        }
        self.choose_one(SyncRow::Files.name(), names, window, cx, move |this, at, window, cx| {
            if let Some(file) = files.get(at) {
                this.open_look(file, window, cx);
            }
        });
    }

    /// A list in the palette; `then` gets the place of the line chosen.
    fn choose_one(
        &mut self,
        label: &str,
        names: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Shell, usize, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let theme = self.theme;
        let entry = |name: String| Entry {
            name,
            path: PathBuf::new(),
            tags: Arc::default(),
            days: None,
            said: String::new(),
            faded: false,
        };
        let entries = names.into_iter().map(entry).collect();
        let palette = cx.new(|cx| Palette::choose_entries(label, entries, 0, None, theme, cx));
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            let chosen = palette.read(cx).chosen();
            match event {
                PaletteEvent::Submit(_) => {
                    this.leave_choice(window, cx);
                    if let Some(at) = chosen {
                        then(this, at, window, cx);
                    }
                }
                PaletteEvent::Dismiss => this.leave_choice(window, cx),
                _ => {}
            }
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    fn leave_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.focus_pane(self.active, window, cx);
        cx.notify();
    }
}
