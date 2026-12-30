//! Adding a source: what « Add source » and « New reference » ask of the library.

use ::library::{
    library::{Added, KeyInputs, Sought as Same},
    manual::manual_reference,
    metadata::{lookup::SourceFailure, types::ReferenceData},
    traits::{HttpError, LibraryError},
};

use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::library::{
    add::{Add, AddEvent, Answer, Found, Sought},
    dialog::Step,
    new_reference::{Known, NewReference, NewReferenceEvent},
};
use ::library::{identifiers::IdentifierKind, metadata::http::SourceError, settings::setting_path};

/// What a lookup came to.
enum Looked {
    Here(VaultPath),
    Found(Box<Found>),
    /// No service has it, or none answered.
    Nothing(Vec<SourceFailure>),
}

/// A source just filed: its note, its citekey, and what was done.
struct Filed {
    note: VaultPath,
    citekey: String,
    origin: Origin,
}

enum Origin {
    /// The library had it.
    There,
    /// The text its note was made with.
    New(String),
    /// A file of the inbox went with it.
    File,
}

async fn look_up(shelf: Arc<Shelf>, sought: Sought) -> Result<Looked, LibraryError> {
    let library = &shelf.library;
    let result = match &sought {
        Sought::Known(id) => {
            // Without the network if the library has it already.
            if let Some(note) = library.find_identified(id)? {
                return Ok(Looked::Here(note));
            }
            if id.kind == IdentifierKind::Url && !platform::http::is_on_the_web(&id.value) {
                let why = tr(
                    "This address is not one of the web: enter the source by hand.",
                    "Cette adresse n'est pas sur le web : saisissez la source à la main.",
                );
                return Err(LibraryError::Invalid(why.into()));
            }
            shelf.look_up(id).await
        }
        Sought::Book { title, author } => shelf.look_up_book(title, author).await,
    };
    let Some(data) = result.data else { return Ok(Looked::Nothing(result.failed)) };
    if let Some(note) = library.find_existing_on_disk(&Same::from(&data), None)? {
        return Ok(Looked::Here(note));
    }
    let (settings, inputs) = (library.settings(), KeyInputs::from(&data));
    let key = library.make_citekey(&inputs, None)?;
    let name = format!("{}.md", library.format_name(&settings.filename_format, &key, &inputs));
    let folder = setting_path(&settings.references_folder);
    let path = folder.map_or(name.clone(), |folder| format!("{folder}/{name}"));
    let properties = library.properties_for(&data, &key, Some(&settings.default_status));
    let shown = properties.iter().filter(|(_, value)| !value.is_empty());
    let properties = shown.map(|(name, value)| (name.to_string(), value.text())).collect();
    Ok(Looked::Found(Box::new(Found { data, path, properties, silent: silent(&result.failed) })))
}

/// `Crossref did not answer: no answer in time`.
pub(super) fn silent(failed: &[SourceFailure]) -> String {
    let said = failed.iter().map(|f| format!("{} {} {}", f.source, tr("did not answer:", "n'a pas répondu :"), f.why));
    said.collect::<Vec<_>>().join(" · ")
}

fn nothing(typed: &str, failed: &[SourceFailure]) -> String {
    let next = tr("Try again, or enter the source by hand.", "Réessayez, ou saisissez la source à la main.");
    if failed.is_empty() {
        return format!(
            "{} {}. {next}",
            tr("Nothing was found for", "Rien n'a été trouvé pour"),
            logic::lang::quoted(typed)
        );
    }
    let offline = |f: &SourceFailure| matches!(f.why, SourceError::Http(HttpError::Offline(_)));
    if failed.iter().all(offline) {
        let what = tr(
            "No service can be reached: is this computer online?",
            "Aucun service n'est joignable : cet ordinateur est-il en ligne ?",
        );
        return format!("{what} {next}");
    }
    format!("{}. {next}", silent(failed))
}

impl Shell {
    /// « Add source », with the identifier of the clipboard if it holds one.
    pub(super) fn add_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shelf_or_say(cx).is_none() {
            return;
        }
        let held = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        let held = held.trim();
        let known = ::library::identifiers::detect_identifier(held).is_some();
        let theme = self.theme;
        let view = cx.new(|cx| Add::new(if known { held } else { "" }, theme, cx));
        cx.subscribe_in(&view, window, |this, view, event, window, cx| match event {
            AddEvent::LookUp(sought) => this.look_up_source(view, sought.clone(), window, cx),
            AddEvent::File => {
                let Answer::Found(found) = &view.read(cx).answer else { return };
                let data = found.data.clone();
                let step = this.file_source(view.entity_id(), data, None, window, cx);
                view.update(cx, |view, _| view.step = step);
            }
            AddEvent::ByHand => {
                let sought = view.read(cx).sought(cx);
                let author = if let Some(Sought::Book { author, .. }) = sought { author } else { String::new() };
                let typed = view.read(cx).text(cx);
                this.new_reference(&typed, &author, window, cx);
            }
            AddEvent::Open(note) => {
                this.close_dialog(window, cx);
                this.open_source(note, window, cx);
            }
            AddEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
    }

    fn look_up_source(&mut self, view: &Entity<Add>, sought: Sought, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let asked = view.downgrade();
        let task = self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(look_up(shelf, sought)),
            move |_, looked, _, cx| {
                asked
                    .update(cx, |add, cx| {
                        let typed = add.text(cx);
                        (add.answer, add.step) = match looked {
                            Ok(Looked::Here(note)) => (Answer::Here(note), Step::Ready),
                            Ok(Looked::Found(found)) => (Answer::Found(found), Step::Ready),
                            Ok(Looked::Nothing(failed)) => (Answer::None, Step::Failed(nothing(&typed, &failed))),
                            Err(why) => (Answer::None, Step::Failed(why.to_string())),
                        };
                        cx.notify();
                    })
                    .ok();
            },
        );
        view.update(cx, |add, cx| {
            add.step = Step::Loading(tr("Looking it up", "Recherche en cours").into());
            add.asking = Some(task);
            cx.notify();
        });
    }

    /// « New reference », with what was typed elsewhere: an identifier or a title, and an author.
    pub(super) fn new_reference(&mut self, typed: &str, author: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.describe_source(&Known::typed(typed, author), None, window, cx);
    }

    /// The same, for a `file` of the inbox that goes with the source.
    pub(super) fn describe_source(
        &mut self,
        known: &Known,
        file: Option<VaultPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shelf_or_say(cx).is_none() {
            return;
        }
        let theme = self.theme;
        let view = cx.new(|cx| NewReference::new(known, theme, window, cx));
        cx.subscribe_in(&view, window, move |this, view, event, window, cx| match event {
            NewReferenceEvent::Create(input) => {
                let step = match manual_reference(input) {
                    Ok(data) => this.file_source(view.entity_id(), data, file.clone(), window, cx),
                    Err(why) => Step::Failed(why.to_string()),
                };
                view.update(cx, |view, cx| {
                    view.step = step;
                    cx.notify();
                });
            }
            NewReferenceEvent::Open(note) => {
                this.close_dialog(window, cx);
                this.open_source(note, window, cx);
            }
            // It came from the inbox, where the next file waits.
            NewReferenceEvent::Cancel if file.is_some() => this.show_inbox(window, cx),
            NewReferenceEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
    }

    /// Makes the note of a source and opens it. The step the dialog is then in: it closes once the note is there.
    fn file_source(
        &mut self,
        dialog: gpui::EntityId,
        data: ReferenceData,
        attached: Option<VaultPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Step {
        let Some(shelf) = self.shelf_or_say(cx) else { return Step::Idle };
        // The source that takes the file may be one that is open.
        if attached.is_some() && !self.ready_for_library(None, cx) {
            return Step::Idle;
        }
        let from = data.source.clone();
        let file = |shelf: Arc<Shelf>| async move {
            let turn = shelf.library.exclusive().await?;
            let status = turn.settings().default_status.clone();
            if let Some(attached) = attached {
                let note = match turn.find_existing_on_disk(&Same::from(&data), None)? {
                    Some(note) => {
                        turn.attach(&note, &attached, &(&data).into())?;
                        note
                    }
                    None => turn.create_with_file(&data, &status, &attached)?.note,
                };
                return Ok(Filed { citekey: turn.citekey_of(&note), note, origin: Origin::File });
            }
            let added = turn.add(&data, &status)?;
            let (note, new) = match added {
                Added::New(note) => (note, true),
                Added::Existing(note) => (note, false),
            };
            let origin = if new { Origin::New(turn.vault().read(&note)?) } else { Origin::There };
            Ok(Filed { citekey: turn.citekey_of(&note), note, origin })
        };
        self.ask_library(
            &shelf,
            window,
            cx,
            move |shelf| Box::pin(file(shelf)),
            move |this, filed: Result<Filed, _>, window, cx| match filed {
                Ok(filed) => this.source_filed(dialog, filed, &from, window, cx),
                Err(why) => this.not_filed(dialog, &why, cx),
            },
        )
        .detach();
        Step::Running(tr("Filing it", "Rangement").into())
    }

    fn source_filed(
        &mut self,
        dialog: gpui::EntityId,
        filed: Filed,
        from: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Whoever closed the dialog does something else by now: the note does not take the page.
        let awaited = self.shows_dialog(dialog);
        // Nothing was made: what was typed by hand stays, to be corrected, and says which note has the source.
        if let (Origin::There, true, Some(form)) = (&filed.origin, awaited, self.dialog_of::<NewReference>()) {
            return form.update(cx, |form, cx| form.is_there(filed.note, &filed.citekey, cx));
        }
        if awaited {
            self.close_dialog(window, cx);
        }
        let Some(shelf) = self.library.shelf.clone() else { return };
        let path = shelf.index().vault().absolute(&filed.note);
        let text = match filed.origin {
            Origin::New(text) => text,
            Origin::There => {
                self.say(Tone::Info, tr("Already in your library", "Déjà dans votre bibliothèque"), cx);
                return if awaited {
                    self.open_source(&filed.note, window, cx)
                };
            }
            Origin::File => {
                self.follow_library_moves(cx);
                self.say(Tone::Done, format!("{} {}", tr("Filed with", "Rangé avec"), filed.citekey), cx);
                return if awaited {
                    self.open_source(&filed.note, window, cx)
                };
            }
        };
        self.made_by_library(&path, &text, cx);
        if awaited {
            self.open_source(&filed.note, window, cx);
        }
        let origin = if from.is_empty() { String::new() } else { format!(" ({from})") };
        let said = format!("{} {}{origin}", tr("Added", "Ajoutée :"), filed.citekey);
        self.say_with(Tone::Done, said, Some(Undo::TrashNew(path, text)), cx);
    }

    fn not_filed(&mut self, dialog: gpui::EntityId, why: &LibraryError, cx: &mut Context<Self>) {
        let step = Step::Failed(why.to_string());
        if !self.shows_dialog(dialog) {
            self.say(Tone::Failed, why.to_string(), cx);
        } else if let Some(add) = self.dialog_of::<Add>() {
            add.update(cx, |add, _| add.step = step);
        } else if let Some(reference) = self.dialog_of::<NewReference>() {
            reference.update(cx, |reference, _| reference.step = step);
        }
    }

    fn open_source(&mut self, note: &VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(shelf) = self.library.shelf.clone() {
            self.open_from_nav(&shelf.index().vault().absolute(note), window, cx);
        }
    }
}
