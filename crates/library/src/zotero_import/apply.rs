//! Writing what an import prepared, note by note.

use std::collections::HashMap;

use logic::{lang::tr, path::VaultPath};

use super::{
    BACKUP_FOLDER,
    prepare::{Create, Left, Update, Work, prepare, updated},
    report::{Done, import_report_markdown},
};
use crate::{
    importers::{
        plan::ImportPlan,
        undo::{ImportBackup, Moved, Stopped},
    },
    library::{Exclusive, Library, folder_of},
    settings::ImportChoices,
    text::local_date,
    traits::LibraryError,
};

/// How an import is followed, and stopped.
pub struct Run<'a> {
    /// The local hour and minute, for the names of the report and the backup.
    pub time: Option<(u8, u8)>,
    /// Told after each note: how many are done, of how many.
    pub progress: &'a mut (dyn FnMut(usize, usize) + Send),
    /// Asked before each note. Once it says yes, the import ends there, with its report and its backup;
    /// importing again goes on from there.
    pub stop: &'a (dyn Fn() -> bool + Sync),
}

/// What an import did.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub backup: ImportBackup,
    /// What `undo` takes. It is also the setting `lastImportBackup`.
    pub backup_path: VaultPath,
    pub report: VaultPath,
    pub left: Vec<Left>,
}

/// Carries out a plan. The originals and all that is to be done are saved first, and the setting
/// `lastImportBackup` names that file: whatever error comes then, `undo` restores everything.
pub async fn apply(
    library: &Library,
    plan: &ImportPlan,
    choices: &ImportChoices,
    run: Run<'_>,
) -> Result<Imported, LibraryError> {
    let kind = if plan.source == "Zotero" { "Zotero" } else { "Bibliography" };
    let stamp = local_date(library.clock().today(), run.time);
    let mut work = prepare(library, plan, choices, &stamp)?;
    let backup_path = {
        let turn = library.exclusive().await?;
        let name = format!("{}-import {stamp}", kind.to_lowercase());
        let path = save_backup(&turn, &name, &json(&work.backup)?)?;
        turn.change_settings(|s| s.last_import_backup = path.to_string())?;
        path
    };
    let (updates, creates) = (std::mem::take(&mut work.updates), std::mem::take(&mut work.creates));
    let total = updates.len() + creates.len();
    let steps = updates.iter().map(Step::Update).chain(creates.iter().map(Step::Create));
    let mut written: HashMap<String, String> = HashMap::new();
    let mut updated = 0;
    let moved = work.backup.moved();
    for (done, step) in steps.enumerate() {
        if (run.stop)() {
            work.backup.stopped = Some(Stopped { done, total });
            break;
        }
        let turn = library.exclusive().await?;
        let (note, result) = match step {
            Step::Update(update) => (&update.planned.note, change(&turn, update, choices, &moved)),
            Step::Create(create) => {
                (create.path, turn.vault().create(create.path, create.text.as_bytes()).map(|()| create.text.clone()))
            }
        };
        match result {
            Ok(text) => {
                updated += usize::from(matches!(step, Step::Update(_)));
                written.insert(note.to_string(), text);
            }
            Err(e) => work.leave(note, e).map_err(|e| cut_short(done, total, e))?,
        }
        drop(turn);
        (run.progress)(done + 1, total);
    }
    keep_done(&mut work.backup, &written);
    finish(library, plan, choices, work, updated, backup_path, &format!("{kind} import {stamp}")).await
}

#[derive(Clone, Copy)]
enum Step<'a> {
    Update(&'a Update<'a>),
    Create(&'a Create<'a>),
}

/// Renames a note and writes its properties. It gives its new text. Nothing changes when the note was edited
/// since it was read, or its new name was taken.
fn change(turn: &Exclusive, u: &Update, choices: &ImportChoices, moved: &Moved) -> Result<String, LibraryError> {
    let note = &u.planned.note;
    // Earlier renames of this import may have changed its links.
    let (before, after) = (moved.normal(&u.before), moved.normal(&u.after));
    let new_text = |now: &str| {
        if moved.normal(now) != before {
            return Err(LibraryError::Changed(note.clone()));
        }
        let text = updated(turn, u.planned, choices, u.rename_to.is_some(), now)?;
        // Of another text, the backup could not tell that it is the import's.
        if moved.normal(&text) != after {
            let why = tr("the settings changed during the import", "les réglages ont changé pendant l'import");
            return Err(LibraryError::Invalid(why.to_string()));
        }
        Ok(text)
    };
    new_text(&turn.vault().read(note)?)?;
    turn.assert_active()?;
    // Once the note may have its new name, an error ends the import: the backup then keeps the rename, and
    // the undo gives the old name back.
    let late = |e: LibraryError| match e {
        e if e == LibraryError::Cancelled || u.rename_to.is_none_or(|to| !turn.vault().exists(to)) => e,
        e => LibraryError::Io(e.to_string()),
    };
    if let Some(to) = u.rename_to {
        // Taken since the plan: not a rename that moved the note and then failed.
        if turn.vault().exists(to) {
            return Err(LibraryError::NameTaken(to.clone()));
        }
        turn.vault().rename_and_relink(note, to).map_err(late)?;
    }
    let mut text = String::new();
    let edited = turn.edit_text(u.rename_to.unwrap_or(note), |now| {
        text = new_text(now)?;
        Ok(text.clone())
    });
    edited.map_err(late)?;
    Ok(text)
}

/// The backup of an import that ran to its end has what was done, and no more. `written` has the text of each
/// note written, by its first path.
fn keep_done(backup: &mut ImportBackup, written: &HashMap<String, String>) {
    backup.renamed.retain(|r| written.contains_key(&r.from));
    backup.created.retain(|path| written.contains_key(path));
    let moved = backup.moved();
    backup.modified.retain(|note| written.contains_key(&note.path) || moved.touches(&note.text));
    for note in &mut backup.modified {
        note.written = Some(moved.mark(written.get(&note.path).unwrap_or(&note.text)));
    }
    let marks = backup.created.iter().map(|path| (path.clone(), moved.mark(&written[path])));
    backup.created_written = marks.collect();
}

/// Saves the backup, then writes the report.
async fn finish(
    library: &Library,
    plan: &ImportPlan,
    choices: &ImportChoices,
    mut work: Work<'_>,
    updated: usize,
    backup_path: VaultPath,
    name: &str,
) -> Result<Imported, LibraryError> {
    let turn = library.exclusive().await?;
    let done = Done { backup: &work.backup, left: &work.left, updated };
    let text = import_report_markdown(plan, choices, Some(&done));
    let folder = folder_of(&library.settings().references_folder)?.parent();
    // The backup comes first: it is what the undo needs, whatever happens to the report.
    let mut write = || loop {
        let report = turn.free_path(&folder, name, "md", None)?;
        work.backup.report_path = report.to_string();
        turn.assert_active()?;
        turn.vault().write(&backup_path, &json(&work.backup)?)?;
        match turn.vault().create(&report, text.as_bytes()) {
            Err(LibraryError::NameTaken(_)) if turn.vault().exists(&report) => {}
            done => return done.map(|()| report),
        }
    };
    let report = write().map_err(|e: LibraryError| {
        let done = tr(
            "The notes are imported, but the report of the import could not be saved",
            "Les notes sont importées, mais le rapport de l'import n'a pas pu être enregistré",
        );
        LibraryError::Io(format!("{done}: {e}"))
    })?;
    Ok(Imported { backup: work.backup, backup_path, report, left: work.left })
}

/// Creates the backup under a free name: that of an earlier import stays.
fn save_backup(turn: &Exclusive, name: &str, text: &str) -> Result<VaultPath, LibraryError> {
    loop {
        let path = turn.free_path(&VaultPath::new(BACKUP_FOLDER)?, name, "json", None)?;
        match turn.vault().create(&path, text.as_bytes()) {
            // Another device took the name in between.
            Err(LibraryError::NameTaken(_)) if turn.vault().exists(&path) => {}
            done => return done.map(|()| path),
        }
    }
}

fn json(backup: &ImportBackup) -> Result<String, LibraryError> {
    serde_json::to_string(backup).map_err(|e| LibraryError::Invalid(e.to_string()))
}

/// An error that ended the import, with what was already done.
fn cut_short(done: usize, total: usize, e: LibraryError) -> LibraryError {
    if e == LibraryError::Cancelled {
        return e;
    }
    let why = tr(
        "The import stopped on an error. Undo it to restore every note, or run it again to finish. Notes done",
        "L'import s'est arrêté sur une erreur. Annulez-le pour tout rétablir, ou relancez-le pour finir. Notes faites",
    );
    LibraryError::Io(format!("{why}: {done}/{total}. {e}"))
}
