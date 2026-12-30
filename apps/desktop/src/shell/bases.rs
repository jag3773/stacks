//! List views (`.base` files): opening them, telling them of the index, writing the cells they rewrite, making one.
//! The view itself is `views/base`.

use super::*;
use crate::views::base::{BatchAction, COPY_LINKS, CellEdit, Change, ListEvent, ListView};
use ::library::citations::Kind;
use library_citations::Form;
use logic::front::{self, PropertyValue};
use store::{Expect, StoreError, VaultPath};

/// The views kept as they were left, for a way back: their order, their filter, what is selected.
const KEPT: usize = 4;
/// Times a note another program is writing is read again.
const TRIES: usize = 4;
/// Columns of a new base, after the name.
const COLUMNS: usize = 4;

/// The list views of the window, the last opened at the end, and what they asked that needs the window.
#[derive(Default)]
pub(super) struct Lists {
    kept: Vec<Entity<ListView>>,
    asked: Vec<(Entity<ListView>, ListEvent)>,
}

/// The button that adds a source, on the library's own list.
const ADD_SOURCE: &str = "library-add";
/// The one that brings in the references of a file.
const IMPORT: &str = "library-import";

/// The highlights of the PDFs of the selected sources.
const EXTRACT: &str = "library-extract";

/// The citation, then the bibliography, of the selected sources.
const CITATION: &str = "library-citation";
const BIBLIOGRAPHY: &str = "library-bibliography";
/// The batch actions, and one source made of several, for the references of a list.
const BATCH: &str = "library-batch";
const MERGE: &str = "library-merge";

fn selection_actions(library: bool) -> Vec<BatchAction> {
    let mut actions =
        vec![BatchAction { id: COPY_LINKS, label: tr("Copy links", "Copier les liens").into(), least: 1 }];
    if library {
        actions.insert(0, BatchAction { id: BATCH, label: tr("Edit…", "Modifier…").into(), least: 1 });
        actions.push(BatchAction { id: MERGE, label: tr("Merge", "Fusionner").into(), least: 2 });
        actions.push(BatchAction { id: CITATION, label: tr("Copy citation", "Copier la citation").into(), least: 1 });
        let bibliography = tr("Copy bibliography", "Copier la bibliographie");
        actions.push(BatchAction { id: BIBLIOGRAPHY, label: bibliography.into(), least: 1 });
        actions.push(BatchAction {
            id: EXTRACT,
            label: tr("Extract highlights", "Extraire les surlignages").into(),
            least: 1,
        });
    }
    actions
}

fn library_actions() -> Vec<BatchAction> {
    let import = BatchAction { id: IMPORT, label: tr("Import", "Importer").into(), least: 1 };
    vec![import, BatchAction { id: ADD_SOURCE, label: tr("+ Add source", "+ Ajouter une source").into(), least: 1 }]
}

impl Shell {
    /// A list takes the note's place, like a table; the note stays loaded underneath.
    pub(super) fn open_base(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        self.mark_place(cx);
        let known = self.lists.kept.iter().position(|list| list.read(cx).path() == path);
        let list = match known {
            Some(at) => self.lists.kept.remove(at),
            None => {
                let theme = self.theme;
                let list = cx.new(|cx| {
                    let mut list = ListView::new(path.to_path_buf(), theme, cx);
                    list.set_actions(selection_actions(false));
                    list
                });
                cx.subscribe(&list, Self::on_list_event).detach();
                list
            }
        };
        self.lists.kept.push(list.clone());
        let shown: Vec<_> = self.panes.iter().filter_map(|pane| pane.list_view().cloned()).collect();
        while self.lists.kept.len() > KEPT
            && let Some(old) = self.lists.kept.iter().position(|kept| *kept != list && !shown.contains(kept))
        {
            self.lists.kept.remove(old);
        }
        // The view there was may refuse to be left: what it said of its file stays.
        if self.set_file(Some(FileView { path: path.to_path_buf(), kind: FileKind::List(list) }), cx) {
            self.calm();
        }
        cx.notify();
        false
    }

    /// The lists in sight read their rows again if the index changed, and what they asked is done.
    pub(super) fn settle_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover_file(window, cx);
        for (list, event) in std::mem::take(&mut self.lists.asked) {
            self.list_asks(&list, event, window, cx);
        }
        // Those of a vault that was left would keep its index open.
        let root = self.vault.clone().unwrap_or_default();
        self.lists.kept.retain(|list| list.read(cx).path().starts_with(&root));
        let Some(index) = self.indexing.index.clone() else { return };
        let (state, library, shelf) = (self.indexing.state, self.library_list(), self.library.shelf.clone());
        for group in &self.groups {
            if let Some(list) = self.panes.get(group.shown).and_then(Pane::list_view) {
                list.update(cx, |list, cx| {
                    let is_library = library.as_deref() == Some(list.path());
                    list.set_actions(selection_actions(false));
                    // Any list may show references, such as the batch views of the plugin.
                    if let Some(shelf) = shelf.clone() {
                        list.set_own_actions(move |note| shelf.library.is_reference(note), selection_actions(true));
                    }
                    let head = if is_library { library_actions() } else { Vec::new() };
                    list.set_head_actions(head, cx);
                    // Its file has the name of the app: what it lists says more.
                    list.set_title(is_library.then(|| tr("Library", "Bibliothèque")), cx);
                    list.follow(&index, state, cx);
                });
            }
        }
    }

    /// A file or a folder has another name: the lists shown or kept follow theirs.
    pub(super) fn move_lists(&mut self, shift: impl Fn(&PathBuf) -> PathBuf, cx: &mut Context<Self>) {
        for list in &self.lists.kept {
            list.update(cx, |list, _| list.moved(shift(&list.path().to_path_buf())));
        }
    }

    fn on_list_event(&mut self, list: Entity<ListView>, event: &ListEvent, cx: &mut Context<Self>) {
        let event = match event {
            ListEvent::Edit(edit) => return self.write_cell(&list, edit, cx),
            ListEvent::Open(note, aside) => ListEvent::Open(note.clone(), *aside),
            ListEvent::Follow(link, aside) => ListEvent::Follow(link.clone(), *aside),
            ListEvent::Unwritable => {
                let said = tr(
                    "This value has several lines: open the note to change it",
                    "Cette valeur a plusieurs lignes : ouvrez la note pour la changer",
                );
                return self.say(Tone::Info, said, cx);
            }
            ListEvent::Act(id @ (ADD_SOURCE | IMPORT), _) => ListEvent::Act(id, Vec::new()),
            ListEvent::Act(id @ (EXTRACT | CITATION | BIBLIOGRAPHY | BATCH | MERGE), notes) => {
                ListEvent::Act(id, notes.clone())
            }
            ListEvent::Act(id, notes) => return self.act_on_notes(id, notes, cx),
        };
        // Opening needs the window, which `settle_lists` has.
        self.lists.asked.push((list, event));
        cx.notify();
    }

    fn list_asks(&mut self, list: &Entity<ListView>, event: ListEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.panes.iter().position(|pane| pane.list_view() == Some(list)) else { return };
        self.active = pane;
        match event {
            ListEvent::Open(note, aside) => {
                let Some(path) = self.indexing.index.as_ref().map(|index| index.vault().absolute(&note)) else {
                    return;
                };
                if aside {
                    return self.open_aside(&path, window, cx);
                }
                self.open_note(&path, cx);
                window.focus(&self.pane().editor.focus_handle(cx), cx);
            }
            ListEvent::Follow(Link::Wiki(name) | Link::File(name), true) if let Some(path) = self.wiki_path(&name) => {
                self.open_aside(&path, window, cx);
            }
            ListEvent::Follow(link, _) => self.follow(&link, window, cx),
            ListEvent::Act(ADD_SOURCE, _) => self.add_source(window, cx),
            ListEvent::Act(IMPORT, _) => self.import_sources(false, window, cx),
            ListEvent::Act(BATCH, notes) => self.batch_edit(library_batch::Aim::Notes(notes), None, window, cx),
            ListEvent::Act(MERGE, notes) => self.merge_selected(notes, window, cx),
            ListEvent::Act(EXTRACT, notes) => self.extract_notes(notes, window, cx),
            ListEvent::Act(CITATION, notes) => self.copy_formatted(notes, Kind::Citation, Form::Text, window, cx),
            ListEvent::Act(BIBLIOGRAPHY, notes) => {
                self.copy_formatted(notes, Kind::Bibliography, Form::Text, window, cx);
            }
            _ => {}
        }
    }

    /// An action of the bar of a list, on the notes selected in it.
    fn act_on_notes(&mut self, id: &str, notes: &[VaultPath], cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone().filter(|_| id == COPY_LINKS && !notes.is_empty()) else { return };
        let (notes, links) = (notes.to_vec(), self.habits.links);
        // Aside: a whole vault may be selected.
        let work = async move {
            index.read(|index| {
                let link = |note: &VaultPath| {
                    // Two notes of one name: the name alone would lead to one of them, whichever was meant.
                    let alone = index.called(note.name()).len() < 2;
                    links.write(note.as_str(), "", alone, None, false, false)
                };
                notes.iter().map(link).collect::<Vec<_>>()
            })
        };
        cx.spawn(async move |this, cx| {
            let links = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(links.join("\n")));
                let said =
                    logic::lang::plural(links.len(), ("link copied", "lien copié"), ("links copied", "liens copiés"));
                this.say(Tone::Done, format!("{} {said}", logic::lang::number(links.len())), cx);
            })
            .ok();
        })
        .detach();
    }

    /// What is being typed in a cell of the pane's list is written, before the list is left or closed.
    pub(super) fn keep_cell(&mut self, cx: &mut Context<Self>) {
        if let Some(list) = self.pane().list_view().cloned()
            && let Some(edit) = list.update(cx, |list, cx| list.typed(cx))
        {
            self.write_cell(&list, &edit, cx);
        }
    }

    /// Rewrites one property of a note, and nothing else in it.
    // ponytail: on the UI thread, as each save of a note is: one small file.
    fn write_cell(&mut self, list: &Entity<ListView>, edit: &CellEdit, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return };
        let path = index.vault().absolute(&edit.note);
        let open = self.panes.iter().position(|pane| pane.path.as_ref() == Some(&path));
        let written = match open {
            Some(pane) => self.in_pane(pane, |this| this.write_open(edit, cx)),
            None => write_closed(index.vault(), edit).map(|text| {
                if let Some(text) = text {
                    self.note_rewritten(&path, &text);
                    self.graph_changed(cx);
                }
            }),
        };
        if let Err(why) = written {
            list.update(cx, |list, cx| list.refused(&edit.note, cx));
            let what = tr("Not rewritten", "Non réécrite");
            self.say(
                Tone::Failed,
                logic::lang::colon(format!("{what} {}", logic::lang::quoted(edit.note.stem())), why),
                cx,
            );
        }
        self.look(cx);
        cx.notify();
    }

    /// The note is open in the pane: its text there is the one to change, and it can be undone there.
    fn write_open(&mut self, edit: &CellEdit, cx: &mut Context<Self>) -> Result<(), String> {
        let editor = self.pane().editor.clone();
        // What its own card is typing comes first.
        self.keep_card(cx);
        let Some(text) = rewritten(editor.read(cx).text(), edit)? else { return Ok(()) };
        editor.update(cx, |editor, cx| editor.set_front(&text, cx));
        self.pane_mut().dirty = true;
        // A failed save says so itself, and the text stays to be saved.
        self.flush_one(cx);
        Ok(())
    }

    /// A new base for a folder: its notes, with the properties the vault uses most.
    pub(super) fn new_base(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(dir), Some(index)) = (self.diagram_dir(), self.indexing.index.clone()) else { return };
        let vault = index.vault();
        let Some(folder) = vault.relative(&dir) else { return };
        // Those that say how a note is shown or found, not what it is.
        let apart = ["aliases", "alias", "cssclasses", "cssclass", "tags", "tag"];
        let used = self.properties.names.iter().filter(|name| !apart.contains(&name.as_str()));
        let used: Vec<String> = used.take(COLUMNS).cloned().collect();
        let text = logic::base::new_base(&folder, tr("Table", "Tableau"), &used);
        let name = if folder.is_root() { tr("Notes", "Notes") } else { folder.name() };
        // The name is free when it is chosen; one taken since is not replaced.
        let path = vault::free_path(&dir, name, "base");
        let made = vault.relative(&path).ok_or_else(String::new);
        let made = made.and_then(|path| vault.create(&path, text.as_bytes()).map_err(|e| e.why()));
        if let Err(why) = made {
            let what = tr("The base could not be created", "La base n'a pas pu être créée");
            return self.say(Tone::Failed, logic::lang::colon(what, why), cx);
        }
        self.show_new_file(path, window, cx);
    }
}

/// The note with this cell rewritten; `None` when nothing changes. The error says why it cannot be.
fn rewritten(text: &str, edit: &CellEdit) -> Result<Option<String>, String> {
    if let Some(problem) = front::front_matter_problem(text) {
        return Err(problem);
    }
    let cells = front::cells(text);
    let old = cells.iter().find(|cell| cell.name == edit.property);
    // In other letters, the list does not read it: its cell is empty, and what the note holds would be doubled.
    let alike = || cells.iter().find(|cell| cell.name.to_lowercase() == edit.property.to_lowercase());
    if let Some(alike) = alike().filter(|_| old.is_none()) {
        let what = tr("this note writes the property", "cette note écrit la propriété");
        return Err(format!("{what} {}", logic::lang::quoted(&alike.name)));
    }
    if old.is_some_and(|cell| !cell.one_line) {
        return Err(tr("this value has several lines", "cette valeur a plusieurs lignes").to_string());
    }
    let value = match &edit.change {
        Change::Set(value) => value.clone(),
        Change::Typed(typed) => front::retyped(&edit.property, old.map(|cell| &cell.value), typed),
    };
    let now = old.map_or(&PropertyValue::Null, |cell| &cell.value);
    if old.is_some() && *now == value {
        return Ok(None);
    }
    // Another program changed it after the list read it: the person who typed never saw what they would replace.
    if (now.text(), now.items()) != (edit.was.text(), edit.was.items()) {
        let what = tr("its value changed elsewhere in the meantime", "sa valeur a changé ailleurs entre-temps");
        return Err(what.to_string());
    }
    let new = front::set_property(text, &edit.property, &value);
    if new == text {
        return Err(tr("this property could not be written", "cette propriété n'a pas pu être écrite").to_string());
    }
    Ok(Some(new))
}

/// Rewrites the cell in a note no tab shows, over the text it was read with: another program that writes it at the
/// same moment loses nothing. The new text, if there is one.
fn write_closed(vault: &store::Vault, edit: &CellEdit) -> Result<Option<String>, String> {
    let mut tries = 0;
    loop {
        tries += 1;
        let text = vault.read_text(&edit.note).map_err(|e| e.why())?;
        let Some(new) = rewritten(&text, edit)? else { return Ok(None) };
        match vault.write_expecting(&edit.note, new.as_bytes(), Expect::Content(text.as_bytes())) {
            Ok(_) => return Ok(Some(new)),
            Err(StoreError::ChangedOnDisk(_)) if tries < TRIES => {}
            Err(e) => return Err(e.why()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two programs rewrite each its own property of one note, at the same moment, many times: every value
    /// written is found there the next time.
    #[test]
    fn a_cell_written_as_another_program_writes_takes_nothing_away() {
        const TIMES: usize = 150;
        let root = platform::scratch::TempDir::new("cells-at-once");
        std::fs::write(root.join("X.md"), "---\na: v0\nb: v0\n---\n").unwrap();
        let vault = store::Vault::open(&root).unwrap();
        let text = |n: usize| PropertyValue::Text(format!("v{n}"));
        let write = |property: &str| {
            for n in 0..TIMES {
                let note = VaultPath::new("X.md").unwrap();
                let change = Change::Set(text(n + 1));
                let edit = CellEdit { note, property: property.into(), was: text(n), change };
                // Refused when the file changed each time it was read: asked again, as a person would.
                let done = (0..200).find_map(|_| write_closed(&vault, &edit).ok());
                assert!(done.is_some(), "{property} no longer holds v{n}: {:?}", vault.read_text(&edit.note));
            }
        };
        std::thread::scope(|threads| {
            threads.spawn(|| write("a"));
            threads.spawn(|| write("b"));
        });
        let end = std::fs::read_to_string(root.join("X.md")).unwrap();
        assert_eq!(end, format!("---\na: v{TIMES}\nb: v{TIMES}\n---\n"));
    }
}
