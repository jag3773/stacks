//! Git sync: committing, fetching, merging and pushing the vault, connecting and cloning.

use super::*;

/// Commands of a vault's git folder shown in the question about them.
const SHOWN: usize = 8;

/// What is kept of them once the user let them run.
fn allowed(orders: &git::Orders) -> String {
    format!("git {}", orders.fingerprint)
}

impl Shell {
    /// Syncs the vault in one action: commit everything, fetch, merge, push. The
    /// network works in a background task, input stays free; a vault with no linked repository
    /// first asks for the repository address.
    pub(super) fn git_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        if self.syncing {
            return;
        }
        self.flush(cx);
        let linked = match git::linked(&root) {
            Ok(linked) => linked,
            Err(e) => return self.sync_failed(&e, cx),
        };
        match git::orders(&root) {
            Ok(orders) if orders.list.is_empty() || library_command::is_allowed(&allowed(&orders)) => {}
            Ok(orders) => return self.ask_orders(orders, window, cx),
            Err(e) => return self.sync_failed(&e, cx),
        }
        if !linked {
            let label = tr("Address of an empty git repository", "Adresse d'un dépôt git vide");
            let why = tr(
                "Sync keeps this vault the same on all your computers, through a private git repository on a server such as GitHub, GitLab or Codeberg. Create an empty repository there, paste its address here and press Enter: your notes are sent to it. Esc leaves everything as it is.",
                "La synchronisation garde ce coffre identique sur tous vos ordinateurs, par un dépôt git privé sur un serveur comme GitHub, GitLab ou Codeberg. Créez-y un dépôt vide, collez son adresse ici et appuyez sur Entrée : vos notes y sont envoyées. Échap laisse tout en l'état.",
            );
            return self.ask_text(label, Some(why), window, cx, |this, url, _, cx| this.git_connect(url, cx));
        }
        // What an interrupted sync left to settle counts as this one's.
        let settled = match git::save(&root) {
            Ok(copies) => copies.len(),
            Err(e) => return self.sync_failed(&e, cx),
        };
        self.syncing = true;
        self.say(Tone::Busy, tr("Syncing the vault…", "Synchronisation du coffre…"), cx);
        let (date, host) = (date_name(today()), git::host());
        cx.spawn(async move |this, cx| {
            let (mut received, mut conflicts, mut sent) = (0, settled, 0);
            // Rejected because another machine pushed in the meantime: fetch again,
            // three times at most.
            let busy = tr(
                "the server keeps receiving from another machine: try again.",
                "le serveur reçoit sans cesse d'une autre machine : réessayez.",
            );
            let mut outcome = Err(git::Fail::Told(busy.to_string()));
            for _ in 0..3 {
                let fetch_root = root.clone();
                if let Err(e) = cx.background_executor().spawn(async move { git::fetch(&fetch_root) }).await {
                    outcome = Err(e);
                    break;
                }
                // The local part runs in one go on this thread: nothing can slip in
                // between saving what was just typed and the merge, so nothing
                // typed is lost and nothing received is overwritten.
                // ponytail: the interface is frozen during the merge (a few tenths of a
                // second); move it to a background task with input held back if a very large
                // vault makes it noticeable.
                let merged = this.update(cx, |this, cx| {
                    this.flush(cx);
                    let merged = git::merge(&root, &date, &host);
                    this.reread_panes(cx);
                    this.rescan(cx);
                    merged
                });
                let merged = match merged {
                    Ok(Ok(merged)) => merged,
                    Ok(Err(e)) => {
                        outcome = Err(e);
                        break;
                    }
                    Err(_) => return,
                };
                (received, conflicts, sent) =
                    (received + merged.received, conflicts + merged.conflicts.len(), merged.sent);
                if !merged.ahead {
                    outcome = Ok(());
                    break;
                }
                let push_root = root.clone();
                match cx.background_executor().spawn(async move { git::push(&push_root) }).await {
                    Ok(git::Pushed::Done) => {
                        outcome = Ok(());
                        break;
                    }
                    Ok(git::Pushed::Rejected) => {}
                    Err(e) => {
                        outcome = Err(e);
                        break;
                    }
                }
            }
            this.update(cx, |this, cx| {
                this.syncing = false;
                this.sync_broken = outcome.is_err();
                if outcome.is_ok() {
                    this.settings.synced = Some(time_name(clock()));
                }
                match outcome {
                    Err(e) => this.sync_failed(&e, cx),
                    Ok(()) if sent + received + conflicts == 0 => {
                        this.say(Tone::Done, tr("Already up to date", "Déjà à jour"), cx)
                    }
                    Ok(()) => {
                        let mut told = format!(
                            "{} {sent} {}, {received} {}",
                            tr("Synced:", "Synchronisé :"),
                            if sent > 1 { tr("sent", "envoyés") } else { tr("sent", "envoyé") },
                            if received > 1 { tr("received", "reçus") } else { tr("received", "reçu") },
                        );
                        if conflicts > 0 {
                            let kept = if conflicts > 1 {
                                tr(
                                    "conflicts, both versions kept (see \"(conflict …)\")",
                                    "conflits, les deux versions gardées (voir « (conflict …) »)",
                                )
                            } else {
                                tr(
                                    "conflict, both versions kept (see \"(conflict …)\")",
                                    "conflit, les deux versions gardées (voir « (conflict …) »)",
                                )
                            };
                            told.push_str(&format!(" · {conflicts} {kept}"));
                        }
                        this.say(Tone::Done, told, cx)
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// The `.git` folder came with commands of its own: they run once the user let them, on this computer.
    fn ask_orders(&mut self, orders: git::Orders, window: &mut Window, cx: &mut Context<Self>) {
        let more = orders.list.len().saturating_sub(SHOWN);
        let more = format!("… {} {more}", tr("and others:", "et d'autres :"));
        let mut lines = vec![tr(
            "The git folder of this vault has commands of its own, which a sync runs:",
            "Le dossier git de ce coffre a ses propres commandes, qu'une synchronisation lance :",
        )];
        lines.extend(orders.list.iter().take(SHOWN).map(String::as_str));
        lines.extend((orders.list.len() > SHOWN).then_some(more.as_str()));
        lines.push(tr(
            "Allow them only if you know what they do: they can do anything you can on this computer. You are asked again only if they change.",
            "Ne les autorisez que si vous savez ce qu'elles font : elles peuvent tout ce que vous pouvez sur cet ordinateur. La question n'est reposée que si elles changent.",
        ));
        let title = tr("Run this vault's git commands?", "Lancer les commandes git de ce coffre ?");
        let known = allowed(&orders);
        let allow = move |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            this.close_dialog(window, cx);
            this.allow_command(&known, cx);
            this.git_sync(window, cx);
        };
        self.risky_question(title, &lines, allow, window, cx);
    }

    pub(super) fn sync_failed(&mut self, why: &git::Fail, cx: &mut Context<Self>) {
        self.syncing = false;
        self.sync_broken = true;
        self.say(Tone::Failed, logic::lang::colon(tr("Sync failed", "Synchronisation impossible"), why.text()), cx);
    }

    /// Links the vault to an empty remote repository, and pushes what it contains.
    pub(super) fn git_connect(&mut self, url: String, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        if self.syncing {
            return;
        }
        self.flush(cx);
        self.syncing = true;
        self.say(Tone::Busy, tr("Connecting the vault…", "Liaison du coffre…"), cx);
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { git::connect(&root, &url) }).await;
            this.update(cx, |this, cx| {
                this.syncing = false;
                match done {
                    Ok(()) => {
                        this.sync_broken = false;
                        this.read_remote();
                        this.say(
                            Tone::Done,
                            tr(
                                "Vault connected: it syncs with this repository from now on",
                                "Coffre relié : il se synchronise désormais avec ce dépôt",
                            ),
                            cx,
                        )
                    }
                    Err(e) => this.say(
                        Tone::Failed,
                        logic::lang::colon(tr("Not connected", "Liaison impossible"), e.text()),
                        cx,
                    ),
                }
            })
            .ok();
        })
        .detach();
    }

    /// "Clone a vault": the repository address, then the folder to put it in.
    pub(super) fn ask_clone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.already_cloning(cx) {
            return;
        }
        let label = tr("Address of the git repository to clone", "Adresse du dépôt git à cloner");
        self.ask_text(label, None, window, cx, |_, url, window, cx| {
            let paths = cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(tr("Clone into this folder", "Cloner dans ce dossier").into()),
            });
            cx.spawn_in(window, async move |this, cx| {
                if let Ok(Ok(Some(paths))) = paths.await
                    && let Some(parent) = paths.into_iter().next()
                {
                    this.update_in(cx, |this, window, cx| this.clone_to(url, parent, window, cx)).ok();
                }
            })
            .detach();
        });
    }

    /// One clone at a time: a second one is refused, and said.
    fn already_cloning(&mut self, cx: &mut Context<Self>) -> bool {
        if self.settings.cloning {
            let wait = tr(
                "A vault is already being cloned: wait until it is done",
                "Un coffre est déjà en cours de clonage : attendez qu'il soit terminé",
            );
            self.say(Tone::Info, wait, cx);
        }
        self.settings.cloning
    }

    /// Clones the repository into a new folder of `parent`, which becomes the open vault.
    pub(super) fn clone_to(&mut self, url: String, parent: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.already_cloning(cx) {
            return;
        }
        let into = parent.join(git::folder_of(&url));
        if vault::name_taken(&parent, &git::folder_of(&url)).is_some() {
            let taken = tr("Not cloned: this folder already exists:", "Clonage impossible : ce dossier existe déjà :");
            return self.say(Tone::Failed, format!("{taken} {}", into.display()), cx);
        }
        self.settings.cloning = true;
        self.say(Tone::Busy, tr("Cloning the vault…", "Clonage du coffre…"), cx);
        cx.spawn_in(window, async move |this, cx| {
            let target = into.clone();
            let done = cx.background_executor().spawn(async move { git::clone(&url, &target) }).await;
            this.update_in(cx, |this, window, cx| {
                this.settings.cloning = false;
                if let Err(e) = done {
                    let what = logic::lang::colon(tr("Not cloned", "Clonage impossible"), e.text());
                    return this.say(Tone::Failed, what, cx);
                }
                this.switch_to(into.clone(), window, cx);
                if this.vault.as_ref() == Some(&into) {
                    return this.say(Tone::Done, tr("Vault cloned", "Coffre cloné"), cx);
                }
                // The switch was refused (a sync, a note that cannot be saved): the list of vaults has the clone.
                this.remember_vault(&into);
                let (cloned, open) = (
                    tr("Vault cloned into", "Coffre cloné dans"),
                    tr("open it with \"Switch vault\"", "ouvrez-le par « Changer de coffre »"),
                );
                this.say(Tone::Done, logic::lang::colon(format!("{cloned} {}", into.display()), open), cx)
            })
            .ok();
        })
        .detach();
    }
}
