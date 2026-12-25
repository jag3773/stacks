//! The library's list and its inbox: opened from the side panel, with how much each holds.

use ::library::{
    bases::create_library_base,
    settings::{Settings, setting_path},
};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{
    ask::Ask,
    dialog::Step,
    inbox::{InboxEvent, InboxList},
};

/// How many sources there are, and how many files wait. Both are counted on the disk, one count at a time; the last
/// ones stay while they are.
#[derive(Default)]
pub(super) struct Counts {
    pub(super) sources: Option<usize>,
    pub(super) inbox: Option<usize>,
    /// The state of the index they were counted in, and the settings.
    of: Option<(u64, Arc<Settings>)>,
    counting: bool,
}

impl Shell {
    /// Counts again if the vault or the settings changed.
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
                // Those with a citekey, as in the list.
                let keyed = |note: &VaultPath| !own.library.citekey_of(note).is_empty();
                let sources = own.library.reference_files().ok().map(|files| files.iter().filter(|n| keyed(n)).count());
                (sources, own.inbox.items().ok().map(|items| items.len()))
            };
            let (sources, inbox) = cx.background_executor().spawn(count).await;
            this.update(cx, |this, cx| {
                if !this.is_library(&shelf) {
                    return;
                }
                let counts = &mut this.library.counts;
                counts.counting = false;
                if (counts.sources, counts.inbox) != (sources, inbox) {
                    (counts.sources, counts.inbox) = (sources, inbox);
                    cx.notify();
                }
                // What changed meanwhile.
                this.count_library(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The `.base` file the settings name as the library's list. It may be gone.
    pub(super) fn library_list(&self) -> Option<PathBuf> {
        let shelf = self.library.shelf.as_ref()?;
        Some(shelf.index().vault().absolute(&setting_path(&shelf.library.settings().library_base)?))
    }

    pub(super) fn library_in_sight(&self) -> bool {
        self.pane().file().is_some_and(|file| Some(&file.path) == self.library_list().as_ref())
    }

    /// Opens the library's list, or offers to make it.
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

    /// Makes the library's list, from the folder and the properties of the settings, and opens it.
    pub(super) fn create_library_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let make = |shelf: Arc<Shelf>| async move {
            let turn = shelf.library.exclusive().await?;
            let path = create_library_base(&turn)?;
            // It says what the settings say: they only take its name.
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

    /// What waits to be filed.
    pub(super) fn show_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let (theme, folder) = (self.theme, shelf.library.inbox_folder());
        let read = folder.is_some();
        let view = cx.new(|cx| InboxList::new(folder, theme, cx));
        cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            this.close_dialog(window, cx);
            match event {
                InboxEvent::Open(item) => {
                    if let Some(shelf) = this.library.shelf.clone() {
                        this.open(&shelf.index().vault().absolute(item), window, cx);
                    }
                }
                InboxEvent::ChooseFolder => this.show_library_setting("inbox-folder", window, cx),
                InboxEvent::Cancel => {}
            }
        })
        .detach();
        self.show_dialog(&view, window, cx);
        if read {
            self.ask_library(
                &shelf,
                window,
                cx,
                |shelf| Box::pin(async move { shelf.inbox.items() }),
                move |_, items, _, cx| {
                    view.update(cx, |list, _| match items {
                        Ok(items) => (list.items, list.step) = (items, Step::Ready),
                        Err(why) => list.step = Step::Failed(why.to_string()),
                    });
                },
            )
            .detach();
        }
    }
}
