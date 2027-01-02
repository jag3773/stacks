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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub note: VaultPath,
    pub why: String,
}

pub(super) struct Update<'a> {
    pub planned: &'a PlannedUpdate,
    pub before: String,
    pub after: String,
    pub rename_to: Option<&'a VaultPath>,
}

pub(super) struct Create<'a> {
    pub path: &'a VaultPath,
    pub text: String,
}

pub(super) struct Work<'a> {
    pub updates: Vec<Update<'a>>,
    pub creates: Vec<Create<'a>>,
    pub backup: ImportBackup,
    pub left: Vec<Left>,
}

pub(super) fn prepare<'a>(
    library: &Library,
    plan: &'a ImportPlan,
    choices: &ImportChoices,
    date: &str,
) -> Result<Work<'a>, LibraryError> {
    let mut work = Work { updates: Vec::new(), creates: Vec::new(), backup: ImportBackup::default(), left: Vec::new() };
    for planned in &plan.updates {
        let rename_to = planned.rename_to.as_ref().filter(|to| !library.vault().exists(to));
        let read = || {
            let before = library.vault().read(&planned.note)?;
            let after = updated(library, planned, choices, rename_to.is_some(), &before)?;
            Ok((before, after))
        };
        match read() {
            Ok((before, after)) => work.updates.push(Update { planned, before, after, rename_to }),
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
    work.back_up(library, date)?;
    Ok(work)
}

impl Work<'_> {
    pub fn leave(&mut self, note: &VaultPath, e: LibraryError) -> Result<(), LibraryError> {
        if matches!(e, LibraryError::Io(_) | LibraryError::Cancelled) {
            return Err(e);
        }
        self.left.push(Left { note: note.clone(), why: e.to_string() });
        Ok(())
    }

    fn back_up(&mut self, library: &Library, date: &str) -> Result<(), LibraryError> {
        let renamed = |u: &Update| Some(Renamed { from: u.planned.note.to_string(), to: u.rename_to?.to_string() });
        let renamed = self.updates.iter().filter_map(renamed).collect();
        let mut backup = ImportBackup { version: 1, date: date.to_string(), renamed, ..ImportBackup::default() };
        let moved = backup.moved();
        let saved = |path: &VaultPath, before: &str, after: &str| SavedNote {
            path: path.to_string(),
            text: before.to_string(),
            written: Some(moved.mark(after)),
        };
        let changes = self.updates.iter().filter(|u| u.rename_to.is_some() || u.before != u.after);
        backup.modified = changes.map(|u| saved(&u.planned.note, &u.before, &u.after)).collect();
        if !backup.renamed.is_empty() {
            let known: HashSet<String> = backup.modified.iter().map(|note| note.path.clone()).collect();
            let all = library.vault().list(&VaultPath::root())?;
            for note in all.iter().filter(|p| p.is_note() && !known.contains(p.as_str())) {
                match library.vault().read(note) {
                    Ok(text) if moved.touches(&text) => backup.modified.push(saved(note, &text, &text)),
                    Err(e @ LibraryError::Io(_)) => return Err(e),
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
        new.set(&name, u.note.stem().into());
    }
    for (key, value) in workflow.iter() {
        if is_empty(new.get(key)) {
            new.set(key, value.clone());
        }
    }
    new.write(&old, &text)
}

fn repaired(note: &VaultPath, text: &str) -> String {
    let block = front::block(text).filter(|_| front::read_problem(text).is_some());
    match block.zip(VaultNote::read(note.clone(), text).repaired) {
        Some((at, repaired)) => format!("{}{}{}", &text[..at.start], repaired.block, &text[at.end..]),
        None => text.to_string(),
    }
}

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

fn properties(library: &Library, record: &Record, extras: &Extras, note: &VaultPath) -> (Properties, Properties) {
    let mut biblio = library.properties_for(&record.data, &extras.citekey, None);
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
