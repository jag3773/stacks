use super::*;
use platform::config;
use update::{Ready, Release};

const AGAIN: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub(super) struct Job {
    watch: Option<Task<()>>,
    downloading: bool,
    pub(super) ready: Option<Ready>,
}

pub(super) fn label(updates: Updates) -> &'static str {
    match updates {
        Updates::Install => tr("Install automatically", "Installer automatiquement"),
        Updates::Tell => tr("Only tell me", "Seulement me prévenir"),
        Updates::Off => tr("Never check", "Ne jamais chercher"),
    }
}

impl Shell {
    pub(super) fn check_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_job.watch = None;
        if self.prefs.updates == Updates::Off || cfg!(test) {
            return;
        }
        self.update_job.watch = Some(cx.spawn_in(window, async move |this, cx| {
            let mut told = None;
            loop {
                let found = cx.background_executor().spawn(async move { update::check() }).await;
                if let Some(release) = found.filter(|found| told.as_ref() != Some(found)) {
                    told = Some(release.clone());
                    if this.update_in(cx, |this, window, cx| this.new_version(release, window, cx)).is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(AGAIN).await;
            }
        }));
    }

    pub(super) fn new_version(&mut self, release: Release, window: &mut Window, cx: &mut Context<Self>) {
        if self.updating || self.update_job.downloading {
            return;
        }
        if self.prefs.updates == Updates::Install && release.asset.is_some() {
            return self.download(release, window, cx);
        }
        self.update = Some(release);
        cx.notify();
    }

    pub(super) fn check_now(&mut self, cx: &mut Context<Self>) {
        self.say(Tone::Busy, tr("Checking for updates…", "Recherche d'une mise à jour…"), cx);
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let latest = cx.background_executor().spawn(async move { update::check_now() }).await;
            this.update(cx, |this, cx| this.checked(latest, cx)).ok();
        })
        .detach();
    }

    pub(super) fn checked(&mut self, latest: Result<Release, update::Silence>, cx: &mut Context<Self>) {
        match latest {
            Err(why) => self.say(Tone::Failed, why.text(), cx),
            Ok(release) if update::is_new(&release) => {
                self.toasts.retain(|t| t.tone != Tone::Busy);
                self.update = Some(release);
                cx.notify();
            }
            Ok(_) => self.say(
                Tone::Done,
                format!("{} ({})", tr("Stacks is up to date", "Stacks est à jour"), env!("CARGO_PKG_VERSION")),
                cx,
            ),
        }
    }

    pub(super) fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(release) = self.update.clone().filter(|r| r.asset.is_some()) else { return };
        if self.updating || !self.may_close_window(window, cx) {
            return;
        }
        if let Some(ready) = self.update_job.ready.take_if(|ready| ready.is(&release)) {
            return self.installed(Ok(ready), window, cx);
        }
        self.updating = true;
        self.calm();
        cx.notify();
        if !self.update_job.downloading {
            self.download(release, window, cx);
        }
    }

    fn download(&mut self, release: Release, window: &mut Window, cx: &mut Context<Self>) {
        self.update_job.downloading = true;
        self.update_job.ready = None;
        cx.spawn_in(window, async move |this, cx| {
            let wanted = release.clone();
            let result = cx.background_executor().spawn(async move { update::prepare(&wanted) }).await;
            this.update_in(cx, |this, window, cx| this.downloaded(release, result, window, cx)).ok();
        })
        .detach();
    }

    pub(super) fn downloaded(
        &mut self,
        release: Release,
        result: Result<Ready, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.update_job.downloading = false;
        if self.updating {
            return self.installed(result, window, cx);
        }
        match (self.prefs.updates, result) {
            (Updates::Install, result) => self.update_job.ready = result.ok(),
            (_, Ok(ready)) => ready.discard(),
            (_, Err(_)) => {}
        }
        self.update = (self.prefs.updates != Updates::Off).then_some(release);
        cx.notify();
    }

    pub(super) fn installed(&mut self, result: Result<Ready, String>, window: &mut Window, cx: &mut Context<Self>) {
        self.updating = false;
        let done = match result {
            Ok(ready) if self.may_close_window(window, cx) => ready.install(true),
            Ok(ready) => {
                self.update_job.ready = Some(ready);
                self.update = None;
                let wait = tr(
                    "Update ready: save the note, then quit to install it",
                    "Mise à jour prête : enregistrez la note, puis quittez pour l'installer",
                );
                return self.say(Tone::Info, wait, cx);
            }
            Err(why) => Err(why),
        };
        match done {
            Ok(()) => cx.quit(),
            Err(e) => self.say(Tone::Failed, logic::lang::colon(tr("Update failed", "Mise à jour impossible"), e), cx),
        }
    }

    pub(super) fn install_at_quit(&mut self) {
        if let Some(ready) = self.update_job.ready.take() {
            let _ = ready.install(false);
        }
    }

    pub(super) fn toggle_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.prefs.updates == Updates::Off { Updates::Install } else { Updates::Off };
        self.set_updates(to, window, cx);
    }

    pub(super) fn set_updates(&mut self, to: Updates, window: &mut Window, cx: &mut Context<Self>) {
        if self.prefs.updates == to {
            return;
        }
        self.prefs.updates = to;
        self.keep(config::File::Settings, &self.prefs.to_text(), cx);
        self.update = None;
        if let Some(ready) = self.update_job.ready.take() {
            ready.discard();
        }
        self.check_updates(window, cx);
        cx.notify();
    }
}

impl Shell {
    pub(super) fn render_update_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        self.update.clone().map(|release| {
            let banner = status_card(t)
                .max_w_full()
                .flex_wrap()
                .justify_center()
                .gap_y_1()
                .debug_selector(|| "update-banner".into());
            let row =
                |card: Div| div().flex_none().w_full().flex().justify_center().px_4().py_2().bg(t.ground).child(card);
            if self.updating {
                return row(banner.pr_3().child(tr("Updating, Stacks restarts…", "Mise à jour, Stacks redémarre…")));
            }
            let ready = self.update_job.ready.as_ref().is_some_and(|ready| ready.is(&release));
            let (action, install) = match release.asset {
                Some(_) if ready => (tr("Restart to update", "Redémarrer pour mettre à jour"), true),
                Some(_) => (tr("Update", "Mettre à jour"), true),
                None => (tr("Download", "Télécharger"), false),
            };
            row(banner
                .child(format!("{} {}", tr("New version:", "Nouvelle version :"), release.version))
                .child(
                    div().cursor_pointer().text_color(t.accent).hover(|s| s.underline()).child(action).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if install { this.install_update(window, cx) } else { cx.open_url(&update::releases_url()) }
                        }),
                    ),
                )
                .child(
                    div()
                        .id("update-close")
                        .debug_selector(|| "update-close".into())
                        .size(t.px(24.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(t.small())
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover))
                        .child(svg().path("close.svg").size(t.px(14.)).text_color(t.soft))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.update = None;
                                cx.notify();
                            }),
                        ),
                ))
        })
    }
}
