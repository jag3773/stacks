//! What each note of an import becomes, worked out before anything is written.

use std::collections::HashSet;

use logic::{
    front::{self, PropertyValue},
    path::VaultPath,
};

use crate::{
    importers::{
        Record,
        plan::{Extras, ImportPlan, PlannedCreate, PlannedUpdate, VaultNote},
        undo::{ImportBackup, Renamed, SavedNote},
    },
    library::{Library, Properties, is_empty},
    metadata::html::html_to_text,
    properties::PropertyKey,
    settings::ImportChoices,
    traits::LibraryError,
};

/// A note the import leaves as it is, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub note: VaultPath,
    pub why: String,
}

/// A note to change.
pub(super) struct Update<'a> {
    pub planned: &'a PlannedUpdate,
    pub before: String,
    pub rename_to: Option<&'a VaultPath>,
}

/// A note to create, whole.
pub(super) struct Create<'a> {
    pub path: &'a VaultPath,
    pub text: String,
}

/// Everything an import will do, and the backup that undoes it.
pub(super) struct Work<'a> {
    pub updates: Vec<Update<'a>>,
    pub creates: Vec<Create<'a>>,
    pub backup: ImportBackup,
    pub left: Vec<Left>,
}

/// Works out an import. The notes are read again: the user may have edited some since the preview.
pub(super) fn prepare<'a>(
    library: &Library,
    plan: &'a ImportPlan,
    choices: &ImportChoices,
    date: &str,
) -> Result<Work<'a>, LibraryError> {
    let mut work = Work { updates: Vec::new(), creates: Vec::new(), backup: ImportBackup::default(), left: Vec::new() };
    let mut after = Vec::new();
    for planned in &plan.updates {
        let rename_to = planned.rename_to.as_ref().filter(|to| !library.vault().exists(to));
        let read = || {
            let before = library.vault().read(&planned.note)?;
            let after = updated(library, planned, choices, rename_to.is_some(), &before)?;
            Ok((before, after))
        };
        match read() {
            Ok((before, text)) => {
                work.updates.push(Update { planned, before, rename_to });
                after.push(text);
            }
            Err(e) => work.leave(&planned.note, e)?,
        }
    }
    for planned in &plan.creates {
        let free = || match library.vault().exists(&planned.path) {
            true => Err(LibraryError::NameTaken(planned.path.clone())),
            false => created(library, planned, &plan.source),
        };
        match free() {
            Ok(text) => work.creates.push(Create { path: &planned.path, text }),
            Err(e) => work.leave(&planned.path, e)?,
        }
    }
    work.back_up(library, date, &after)?;
    Ok(work)
}

impl Work<'_> {
    /// Leaves a note out. An error of the disk ends the import instead: the next notes would have it too.
    pub fn leave(&mut self, note: &VaultPath, e: LibraryError) -> Result<(), LibraryError> {
        if matches!(e, LibraryError::Io(_) | LibraryError::Cancelled) {
            return Err(e);
        }
        self.left.push(Left { note: note.clone(), why: e.to_string() });
        Ok(())
    }

    /// Fills the backup with all that is to be done. `after` has the new texts of the updates.
    fn back_up(&mut self, library: &Library, date: &str, after: &[String]) -> Result<(), LibraryError> {
        let renamed = |u: &Update| Some(Renamed { from: u.planned.note.to_string(), to: u.rename_to?.to_string() });
        let renamed = self.updates.iter().filter_map(renamed).collect();
        let mut backup = ImportBackup { version: 1, date: date.to_string(), renamed, ..ImportBackup::default() };
        let moved = backup.moved();
        let saved = |path: &VaultPath, before: &str, after: &str| SavedNote {
            path: path.to_string(),
            text: before.to_string(),
            written: Some(moved.mark(after)),
        };
        // A note already as the import wants it is not touched.
        let changes = self.updates.iter().zip(after).filter(|(u, after)| u.rename_to.is_some() || u.before != **after);
        backup.modified = changes.map(|(u, after)| saved(&u.planned.note, &u.before, after)).collect();
        if !backup.renamed.is_empty() {
            // The vault rewrites the links to a note it renames, in any other note.
            let known: HashSet<String> = backup.modified.iter().map(|note| note.path.clone()).collect();
            let all = library.vault().list(&VaultPath::root())?;
            for note in all.iter().filter(|p| p.is_note() && !known.contains(p.as_str())) {
                match library.vault().read(note) {
                    Ok(text) if moved.touches(&text) => backup.modified.push(saved(note, &text, &text)),
                    Err(e @ LibraryError::Io(_)) => return Err(e),
                    // Not text, or gone: it has no link the vault could rewrite.
                    _ => {}
                }
            }
        }
        for create in &self.creates {
            backup.created.push(create.path.to_string());
            backup.created_written.insert(create.path.to_string(), moved.mark(&create.text));
        }
        self.backup = backup;
        Ok(())
    }
}

/// The text of a note once it has the metadata of its record. Its body never changes. A value that is there
/// stays, unless the file's values win, which is for the bibliography only.
pub(super) fn updated(
    library: &Library,
    u: &PlannedUpdate,
    choices: &ImportChoices,
    renamed: bool,
    text: &str,
) -> Result<String, LibraryError> {
    let text = repaired(&u.note, text);
    let old = Properties::of(&text)?;
    let mut new = old.clone();
    let name = library.prop(PropertyKey::Citekey);
    let (biblio, workflow) = properties(library, &u.record, &u.extras, &u.note);
    for (key, value) in biblio.iter() {
        if is_empty(new.get(key)) || choices.zotero_wins && key != name {
            new.set(key, value.clone());
        }
    }
    if renamed {
        new.set(&name, u.extras.citekey.as_str().into());
    } else if u.rename_to.is_some() && is_empty(old.get(&name)) {
        // The new name was taken since the plan: the file name stays the citekey.
        new.set(&name, u.note.stem().into());
    }
    for (key, value) in workflow.iter() {
        if is_empty(new.get(key)) {
            new.set(key, value.clone());
        }
    }
    new.write(&old, &text)
}

/// The text with its properties repaired, when they cannot be read.
fn repaired(note: &VaultPath, text: &str) -> String {
    let block = front::block(text).filter(|_| front::read_problem(text).is_some());
    match block.zip(VaultNote::read(note.clone(), text).repaired) {
        Some((at, repaired)) => format!("{}{}{}", &text[..at.start], repaired.block, &text[at.end..]),
        None => text.to_string(),
    }
}

/// The text of a new note: the template's body, the notes of the record, and its properties.
fn created(library: &Library, c: &PlannedCreate, source: &str) -> Result<String, LibraryError> {
    let mut record = c.record.clone();
    if record.data.title.is_empty() {
        record.data.title = c.extras.citekey.clone();
    }
    let mut body = library.render_body(&record.data, &c.extras.citekey)?;
    let notes: Vec<String> = c.extras.notes.iter().filter_map(|note| html_to_text(note)).collect();
    if !notes.is_empty() {
        body = format!("{}\n\n## {source} notes\n\n{}\n", body.trim_end_matches('\n'), notes.join("\n\n---\n\n"));
    }
    let old = Properties::of(&body)?;
    let mut new = old.clone();
    let (biblio, workflow) = properties(library, &record, &c.extras, &c.path);
    for (key, value) in biblio.iter().chain(workflow.iter()) {
        new.set(key, value.clone());
    }
    new.write(&old, &body)
}

/// The properties a record gives a note: those of the bibliography, then those of the reading workflow.
fn properties(library: &Library, record: &Record, extras: &Extras, note: &VaultPath) -> (Properties, Properties) {
    let mut biblio = library.properties_for(&record.data, &extras.citekey, None);
    // An import says when a source was added only if its file does.
    biblio.remove(&library.prop(PropertyKey::Added));
    let mut workflow = Properties::default();
    let mut put = |key: &str, value: PropertyValue| {
        if !is_empty(&value) {
            workflow.set(key, value);
        }
    };
    let text = |s: &Option<String>| s.as_deref().map_or(PropertyValue::Null, PropertyValue::from);
    let links: Vec<String> = extras.collections.iter().map(|name| format!("[[{name}]]")).collect();
    put(&library.prop(PropertyKey::Collections), links.into());
    put("tags", extras.tags.clone().into());
    put(&library.prop(PropertyKey::Status), text(&extras.status));
    for (key, value) in &extras.tag_properties {
        put(key, value.clone());
    }
    let links: Vec<String> = extras.attachments.iter().map(|file| library.link_to(file, note)).collect();
    put(&library.prop(PropertyKey::Attachments), links.into());
    put(&library.prop(PropertyKey::Added), text(&extras.added));
    put(&library.prop(PropertyKey::Zotero), text(&extras.zotero));
    (biblio, workflow)
}
