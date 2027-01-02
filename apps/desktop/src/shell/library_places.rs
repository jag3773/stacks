use ::library::{
    bases::create_library_base,
    settings::{Settings, setting_path},
};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{ask::Ask, dialog::Step};

#[derive(Default)]
pub(super) struct Counts {
    pub(super) sources: Option<usize>,
    pub(super) inbox: Option<usize>,
    of: Option<(u64, Arc<Settings>)>,
    counting: bool,
}

impl Shell {
    pub(super) fn count_library(&mut self, cx: &mut Context<Self>) {
        let Some(shelf) = self.library.shelf.clone() else { return };
        let (state, settings) = (self.indexing.state, shelf.library.settings());
        let counted = |of: &(u64, Arc<Settings>)| of.0 == state && Arc::ptr_eq(&of.1, &settings);
        if self.library.counts.counting || self.library.counts.of.as_ref().is_some_and(counted) {
            return;
        }
        self.library.counts.counting = true;
        self.library.counts.of = Some((state, settings));
        let own = shelf.clone();
        cx.spawn(async move |this, cx| {
            let count = async move {
                let keyed = |note: &VaultPath| !own.library.citekey_of(note).is_empty();
                let sources = own.library.reference_files().ok().map(|files| files.iter().filter(|n| keyed(n)).count());
                (sources, own.inbox.items().ok().map(|items| items.len()))
            };
            let (sources, inbox) = cx.background_executor().spawn(count).await;
            this.update(cx, |this, cx| {
                if !this.is_library(&shelf) {
                    return;
                }
                this.reread_import(cx);
                let counts = &mut this.library.counts;
                counts.counting = false;
                if (counts.sources, counts.inbox) != (sources, inbox) {
                    (counts.sources, counts.inbox) = (sources, inbox);
                    this.reread_inbox(cx);
                    cx.notify();
                }
                this.count_library(cx);
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn library_list(&self) -> Option<PathBuf> {
        let shelf = self.library.shelf.as_ref()?;
        Some(shelf.index().vault().absolute(&setting_path(&shelf.library.settings().library_base)?))
    }

    pub(super) fn library_in_sight(&self) -> bool {
        self.pane().file().is_some_and(|file| Some(&file.path) == self.library_list().as_ref())
    }

    pub(super) fn show_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shelf_or_say(cx).is_none() {
            return;
        }
        if let Some(list) = self.library_list().filter(|list| list.is_file()) {
            return self.open_from_nav(&list, window, cx);
        }
        let lines = [
            tr(
                "It is a table of your sources, which you can sort, filter and change. It is kept in the vault as a .base file, that Obsidian reads too.",
                "C'est un tableau de vos sources, à trier, filtrer et modifier. Il est gardé dans le coffre en fichier .base, qu'Obsidian lit aussi.",
            ),
            tr("Your notes are not changed.", "Vos notes ne sont pas modifiées."),
        ];
        let title = tr("Your library has no list yet", "Votre bibliothèque n'a pas encore de liste");
        let make = |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            this.answer_step(Step::Running(tr("Making the list", "Création de la liste").into()), cx);
            this.create_library_list(window, cx);
        };
        self.question(title, &lines, tr("Create the list", "Créer la liste"), make, window, cx);
    }

    pub(super) fn create_library_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let make = |shelf: Arc<Shelf>| async move {
            let turn = shelf.library.exclusive().await?;
            let path = create_library_base(&turn)?;
            turn.change_settings(|settings| settings.adopt_base(path.as_str(), None, true))?;
            Ok(shelf.index().vault().absolute(&path))
        };
        self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(make(shelf)),
            |this, made: Result<PathBuf, _>, window, cx| match made {
                Ok(path) => {
                    if this.dialog_of::<Ask>().is_some() {
                        this.close_dialog(window, cx);
                    }
                    this.show_new_file(path, window, cx);
                }
                Err(why) if this.dialog_of::<Ask>().is_some() => {
                    this.answer_step(Step::Failed(why.to_string()), cx);
                }
                Err(why) => this.say(Tone::Failed, why.to_string(), cx),
            },
        )
        .detach();
    }
}
