//! The rows of Stacks Sync in the settings: where it is, the devices, the rules, the files to look at, leaving.

use gpui::AnyElement;
use logic::lang::{number, plural};

use super::{settings_page::Section, sync_state::Mood, *};
use crate::{
    ui::{
        theme::{GREEN, RED},
        widgets::{button, text_button},
    },
    views::library::parts::more,
};

/// Files shown in their row: past that, it says how many more there are.
const SHOWN: usize = 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SyncRow {
    State,
    Devices,
    Rules,
    Files,
    Leave,
}

impl SyncRow {
    pub(super) fn name(self) -> &'static str {
        match self {
            SyncRow::State => "Stacks Sync",
            SyncRow::Devices => tr("Devices of the vault", "Appareils du coffre"),
            SyncRow::Rules => tr("What this device syncs", "Ce que cet appareil synchronise"),
            SyncRow::Files => tr("Files to look at", "Fichiers à regarder"),
            SyncRow::Leave => tr("Stop syncing this folder", "Ne plus synchroniser ce dossier"),
        }
    }

    pub(super) fn line(self) -> &'static str {
        match self {
            SyncRow::State => tr(
                "Your devices kept the same all the time, encrypted, through a storage space of your own (S3, Cloudflare R2).",
                "Vos appareils gardés identiques en permanence, chiffrés, par un espace de stockage à vous (S3, Cloudflare R2).",
            ),
            SyncRow::Devices => tr(
                "Each of them reads and changes every note. Take off one you lost.",
                "Chacun lit et modifie toutes les notes. Retirez celui que vous avez perdu.",
            ),
            SyncRow::Rules => tr(
                "Kinds of files, folders and names to leave out, on this device only.",
                "Sortes de fichiers, dossiers et noms à exclure, sur cet appareil seulement.",
            ),
            SyncRow::Files => tr(
                "Files that cannot be synced, and the copies kept when two devices changed the same lines.",
                "Fichiers impossibles à synchroniser, et copies gardées quand deux appareils ont modifié les mêmes lignes.",
            ),
            SyncRow::Leave => {
                tr("The files stay here, and in the bucket.", "Les fichiers restent ici, et dans le bucket.")
            }
        }
    }

    pub(super) fn key(self) -> &'static str {
        match self {
            SyncRow::State => "stacks",
            SyncRow::Devices => "stacks-devices",
            SyncRow::Rules => "stacks-rules",
            SyncRow::Files => "stacks-files",
            SyncRow::Leave => "stacks-leave",
        }
    }
}

impl Shell {
    /// The sync button of the rail, for Stacks Sync or git: turning while `busy`, with a mark when it is `broken`. The
    /// caller adds the click.
    pub(super) fn sync_button(
        &self,
        busy: bool,
        broken: bool,
        tip: impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView + 'static,
    ) -> Stateful<Div> {
        let t = self.theme;
        button("nav-sync", if busy { "spinner.svg" } else { "sync.svg" }, busy, t)
            .debug_selector(|| "nav-sync".into())
            .relative()
            .tooltip(tip)
            .when(broken && !busy, |d| {
                d.child(
                    div()
                        .debug_selector(|| "nav-sync-broken".into())
                        .absolute()
                        .top(t.px(3.))
                        .right(t.px(3.))
                        .size(t.px(7.))
                        .rounded_full()
                        .bg(t.hue(crate::ui::theme::RED, t.panel)),
                )
            })
    }

    /// The row has something to say: a vault that is not synced has only the first.
    pub(super) fn has_sync_row(&self, row: SyncRow) -> bool {
        match row {
            SyncRow::State => true,
            SyncRow::Files => !self.looks().is_empty(),
            _ => self.stacks.settings.is_some(),
        }
    }

    /// Opens the settings on the sync of this vault.
    pub(super) fn show_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(Some(Section::Sync), window, cx);
        self.pick_setting(Some(settings_page::Row::Sync(SyncRow::State)));
    }

    /// Enter on a row.
    pub(super) fn sync_press(&mut self, row: SyncRow, window: &mut Window, cx: &mut Context<Self>) {
        match row {
            SyncRow::State => self.stacks_now(window, cx),
            SyncRow::Devices => self.list_devices(window, cx),
            SyncRow::Rules => self.edit_stacks_rules(window, cx),
            SyncRow::Files => self.list_looks(window, cx),
            SyncRow::Leave => self.ask_leave_stacks(window, cx),
        }
    }

    /// The control of a row, and what goes under it.
    pub(super) fn render_sync_control(
        &self,
        row: SyncRow,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        let (t, key) = (self.theme, row.key());
        let press = move |id: String, label: &'static str| {
            let name = format!("settings-{key}-{id}");
            text_button(gpui::SharedString::from(name.clone()), label, t).debug_selector(move || name)
        };
        let small = || div().text_size(t.font_small()).text_color(t.soft);
        match row {
            SyncRow::State if self.stacks.settings.is_none() => {
                let set_up = press("setup".into(), tr("Set up…", "Configurer…"))
                    .on_click(cx.listener(|this, _, window, cx| this.set_up_stacks(window, cx)));
                let join = press("join".into(), tr("Join a vault…", "Rejoindre un coffre…"))
                    .on_click(cx.listener(|this, _, window, cx| this.join_stacks(window, cx)));
                let unread = self.stacks_said().map(|said| small().child(said.text).into_any_element());
                let both = div().flex().flex_wrap().gap_1().children(unread.is_none().then_some(set_up)).child(join);
                (Some(both.into_any_element()), unread)
            }
            SyncRow::State => {
                let on = self.stacks.is_on();
                let now = press("now".into(), tr("Sync now", "Synchroniser maintenant"))
                    .on_click(cx.listener(|this, _, window, cx| this.stacks_now(window, cx)));
                let label = if on { tr("Pause", "Mettre en pause") } else { tr("Resume", "Reprendre") };
                let pause = press("pause".into(), label)
                    .on_click(cx.listener(|this, _, window, cx| this.pause_stacks(window, cx)));
                let both = div().flex().flex_wrap().gap_1().children(on.then_some(now)).child(pause);
                let state = self.stacks_said().map(|said| {
                    let color = match said.mood {
                        Mood::Good => t.hue(GREEN, t.bg),
                        Mood::Stopped => t.hue(RED, t.bg),
                        _ => t.soft,
                    };
                    small().debug_selector(|| "settings-stacks-state".into()).text_color(color).child(said.text)
                });
                let counts = self.stacks_counts();
                let counts = counts.map(|said| small().debug_selector(|| "settings-stacks-counts".into()).child(said));
                let below = div().flex().flex_col().gap(t.px(2.)).children(state).children(counts);
                (Some(both.into_any_element()), Some(below.into_any_element()))
            }
            SyncRow::Devices => {
                let add = press("add".into(), tr("Add a device…", "Ajouter un appareil…"))
                    .on_click(cx.listener(|this, _, window, cx| this.add_device(window, cx)));
                let line = |name: String, me: bool| {
                    let mark = me.then(|| small().child(tr("this device", "cet appareil")));
                    div()
                        .flex()
                        .items_center()
                        .gap(t.px(10.))
                        .child(div().min_w_0().truncate().child(name))
                        .children(mark)
                };
                let list = div().debug_selector(|| "settings-stacks-list".into()).flex().flex_col().gap(t.px(4.));
                let list = match &self.stacks.devices {
                    // Not read yet, or out of reach: this one is known.
                    None => list
                        .children(self.stacks.settings.as_ref().map(|s| line(sync_state::device_name(&s.name), true))),
                    Some(devices) => list.children(devices.iter().enumerate().map(|(at, (device, me))| {
                        let taken = device.clone();
                        let off = (!me).then(|| {
                            press(format!("off-{at}"), tr("Take off…", "Retirer…")).on_click(
                                cx.listener(move |this, _, window, cx| this.ask_take_off(taken.clone(), window, cx)),
                            )
                        });
                        line(sync_state::device_label(device, devices), *me).children(off)
                    })),
                };
                let access = self.has_access().then(|| {
                    press("access".into(), sync_access::change())
                        .on_click(cx.listener(|this, _, window, cx| this.change_access(window, cx)))
                });
                let both = div().flex().flex_wrap().gap_1().child(add).children(access);
                (Some(both.into_any_element()), Some(list.into_any_element()))
            }
            SyncRow::Rules => {
                let edit = press("edit".into(), tr("Change…", "Modifier…"))
                    .on_click(cx.listener(|this, _, window, cx| this.edit_stacks_rules(window, cx)));
                let below = self.stacks.settings.as_ref().map(|settings| {
                    let count = settings.rules.len();
                    let count = format!("{} {}", number(count), plural(count, ("rule", "règle"), ("rules", "règles")));
                    let warning = settings.warning().map(|warning| {
                        let line = small().debug_selector(|| "settings-stacks-warning".into());
                        line.text_color(t.hue(RED, t.bg)).child(warning)
                    });
                    div()
                        .flex()
                        .flex_col()
                        .gap(t.px(2.))
                        .child(small().child(count))
                        .children(warning)
                        .into_any_element()
                });
                (Some(edit.into_any_element()), below)
            }
            SyncRow::Files => {
                let looks = self.looks();
                let count = looks.len();
                let lines = looks.into_iter().take(SHOWN).enumerate().map(|(at, look)| {
                    let line =
                        small().id(("stacks-look", at)).debug_selector(move || format!("settings-stacks-file-{at}"));
                    let line = line.child(look.text);
                    match look.file {
                        None => line,
                        Some(file) => line.cursor_pointer().text_color(t.accent).hover(|s| s.bg(t.hover)).on_click(
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_look(&file, window, cx);
                            }),
                        ),
                    }
                });
                let lines: Vec<_> = lines.collect();
                let list = div().flex().flex_col().gap(t.px(2.)).children(lines).children(more(count, SHOWN, t));
                (None, Some(list.into_any_element()))
            }
            SyncRow::Leave => {
                let leave = press("leave".into(), tr("Stop…", "Arrêter…"))
                    .on_click(cx.listener(|this, _, window, cx| this.ask_leave_stacks(window, cx)));
                (Some(leave.into_any_element()), None)
            }
        }
    }
}
