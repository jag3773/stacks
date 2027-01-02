use super::*;
use platform::config;

impl Shell {
    pub(super) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if !self.prefs.updates || cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { update::check() }).await;
            this.update(cx, |this, cx| {
                if this.prefs.updates && found.is_some() {
                    this.update = found;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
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

    pub(super) fn checked(&mut self, latest: Result<update::Release, update::Silence>, cx: &mut Context<Self>) {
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
        let Some((url, sha256)) = self.update.as_ref().and_then(|r| Some((r.asset.clone()?, r.sha256.clone()))) else {
            return;
        };
        if self.updating || !self.may_close_window(window, cx) {
            return;
        }
        self.updating = true;
        self.calm();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { update::install(&url, sha256.as_deref()) }).await;
            this.update_in(cx, |this, window, cx| this.installed(result, window, cx)).ok();
        })
        .detach();
    }

    pub(super) fn installed(&mut self, result: Result<(), String>, window: &mut Window, cx: &mut Context<Self>) {
        self.updating = false;
        match result {
            Err(e) => self.say(Tone::Failed, logic::lang::colon(tr("Update failed", "Mise à jour impossible"), e), cx),
            Ok(()) if self.may_close_window(window, cx) => cx.quit(),
            Ok(()) => {
                self.update = None;
                let wait = tr(
                    "Update installed: save the note, then quit to start the new version",
                    "Mise à jour installée : enregistrez la note, puis quittez pour lancer la nouvelle version",
                );
                self.say(Tone::Info, wait, cx);
            }
        }
    }

    pub(super) fn toggle_updates(&mut self, cx: &mut Context<Self>) {
        self.prefs.updates = !self.prefs.updates;
        self.keep(config::File::Settings, &self.prefs.to_text(), cx);
        self.update = None;
        self.check_updates(cx);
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
            let (action, install) = match release.asset {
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
