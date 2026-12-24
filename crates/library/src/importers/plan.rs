//! What an import does: which note each record goes to, what is written there, what is created, renamed or
//! only reported. Nothing is written here, so a plan is also its preview.
//!
//! The rules come from moving a real library of a few thousand items:
//!
//! - A note that exists has properties added, and its body is never changed. A block of properties that is
//!   not valid YAML is repaired, not skipped.
//! - A record finds its note by the file name, then the citekey property, a zotero://select link, a DOI or
//!   ISBN found once, a title found once. Importing again so finds the same notes.
//! - Citekeys drift. A note named by an old key can be renamed to the new one, unless a note has that name:
//!   the two are then doubles to merge by hand.
//! - A collection may be a step of the reading ("To read") and become a status, or hold everything and be
//!   dropped. A tag may become a property ("Own" is `owned: true`).
//! - With a whole Zotero library, the notes of group libraries, which it does not hold, are set aside, and
//!   those whose item is gone are listed.

mod extras;
mod matching;
mod note;
mod report;
mod tags;

use std::collections::{HashMap, HashSet};

use logic::{lang::tr, path::VaultPath};

use matching::{Candidate, Catalog, Matches, low, zotero_id};

pub use extras::Extras;
pub use note::{Properties, Repaired, VaultNote, has_annotations, repair_properties};
pub use report::*;
pub use tags::{TagRule, parse_tag_rules, tag_text};

use super::{Diagnostic, Importer, Parsed, Record, record::unique};
use crate::{
    citekey::{CitekeyInput, disambiguate, generate_citekey},
    settings::{ImportChoices, Settings, setting_path},
    template::safe_filename,
    traits::LibraryError,
};

pub struct ImportOptions<'a> {
    pub settings: &'a Settings,
    pub choices: &'a ImportChoices,
    /// The file of the vault an attachment is, if it is there. It gets the path or the link as the file
    /// writes it.
    pub find_attachment: &'a dyn Fn(&str) -> Option<VaultPath>,
}

/// A note that receives the metadata of a record.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedUpdate {
    pub note: VaultPath,
    pub record: Record,
    pub extras: Extras,
    pub matched_by: MatchedBy,
    /// The properties to write first, when those of the note cannot be read.
    pub repaired: Option<Repaired>,
    /// Its new path, when it takes the name of the current citekey.
    pub rename_to: Option<VaultPath>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlannedCreate {
    pub path: VaultPath,
    pub record: Record,
    pub extras: Extras,
}

/// Both lists are in the order of their paths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportPlan {
    /// The name of the format the records came from.
    pub source: String,
    pub updates: Vec<PlannedUpdate>,
    pub creates: Vec<PlannedCreate>,
    pub report: ImportReport,
}

/// How a record without a citekey is named.
struct Naming<'a>(&'a str);

impl Naming<'_> {
    fn citekey(&self, r: &Record) -> Result<String, LibraryError> {
        let input = CitekeyInput { title: &r.data.title, authors: &r.data.family_names, year: r.data.year };
        generate_citekey(&input, self.0)
    }
}

/// The plan of an import into these notes, which are all the reference notes of the vault. The errors are
/// those of the settings: a citekey pattern, or a references folder, that cannot be used.
pub fn plan_import(
    importer: &dyn Importer,
    parsed: Parsed,
    notes: &[VaultNote],
    o: &ImportOptions,
) -> Result<ImportPlan, LibraryError> {
    let Parsed { records, diagnostics, collections } = parsed;
    let mut report = ImportReport { items: records.len(), diagnostics, ..ImportReport::default() };
    report.collections = unique(collections.into_iter().chain(records.iter().flat_map(|r| r.collections.clone())));
    report.collections.sort();
    let folder = setting_path(&o.settings.references_folder).ok_or_else(|| {
        let why = tr(
            "The references folder in the settings is not one",
            "Le dossier des références des réglages n'en est pas un",
        );
        LibraryError::Invalid(why.to_string())
    })?;

    let mut all: Vec<Candidate> = notes.iter().map(|note| Candidate::new(note, o.settings)).collect();
    all.sort_by(|a, b| a.note.path.cmp(&b.note.path));
    let mut names = Names::of(&all);
    // The notes of a group are set aside before any match: no personal item may take one, by any signal.
    let (group, own): (Vec<_>, Vec<_>) = all.into_iter().partition(|note| importer.whole_library() && note.is_group());
    report.group_notes = group.iter().map(|note| note.note.path.clone()).collect();

    let catalog = Catalog::new(&own);
    let default_pattern = Settings::default().citekey_pattern;
    let pattern = &o.settings.citekey_pattern;
    let naming = Naming(if pattern.is_empty() { &default_pattern } else { pattern });
    let matches = catalog.matches(&records, &naming)?;
    report_left_over(&records, &catalog, &matches, importer.whole_library(), &mut report);

    let (rules, _) = parse_tag_rules(&o.choices.tag_rules);
    let mut plan = ImportPlan { source: importer.name().to_string(), report, ..ImportPlan::default() };
    for (record, found) in records.into_iter().zip(&matches.of_record) {
        let report = &mut plan.report;
        report.item_types.insert(record.source_type.clone(), record.data.kind.clone());
        for field in &record.unmapped {
            report.unmapped.entry(field.clone()).or_default().push(record.label.clone());
        }
        if let Some((note, matched_by)) = *found {
            let note = catalog.notes[note].note;
            *report.matched.entry(matched_by).or_default() += 1;
            let rename_to = rename(&record, note, o.choices.rename_to_current_keys, &mut names, report);
            // Without a rename, the file name stays the citekey.
            let same = |key: &&String| rename_to.is_some() || low(key) == low(note.path.stem());
            let citekey =
                record.citekey.as_ref().filter(same).map_or_else(|| note.path.stem().to_string(), String::clone);
            let extras = extras::extras_of(&record, citekey, Some(note), &rules, o, report);
            if note.repaired.is_some() {
                report.repaired_notes.push(note.path.clone());
            }
            report.notes_not_copied += extras.notes.len();
            let repaired = note.repaired.clone();
            plan.updates.push(PlannedUpdate {
                note: note.path.clone(),
                record,
                extras,
                matched_by,
                repaired,
                rename_to,
            });
        } else if let Some((path, citekey)) = new_note(&record, &catalog, &naming, &folder, o, &mut names, report)? {
            let extras = extras::extras_of(&record, citekey, None, &rules, o, report);
            plan.creates.push(PlannedCreate { path, record, extras });
        }
    }
    plan.updates.sort_by(|a, b| a.note.cmp(&b.note));
    plan.creates.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(plan)
}

/// The file names and citekeys in use, those of group notes included, and those the plan gives.
struct Names {
    files: HashSet<String>,
    keys: HashSet<String>,
    /// Keys no letter can tell apart any more.
    exhausted: HashSet<String>,
}

impl Names {
    fn of(notes: &[Candidate]) -> Names {
        Names {
            files: notes.iter().map(|note| note.name.clone()).collect(),
            keys: notes.iter().filter_map(|note| note.citekey.clone()).collect(),
            exhausted: HashSet::new(),
        }
    }

    /// The first free form of a key.
    fn free(&mut self, key: String) -> Result<String, String> {
        let taken = |key: &str| self.files.contains(&low(key)) || self.keys.contains(&low(key));
        if !self.exhausted.contains(&key) {
            match disambiguate(&key, taken) {
                Ok(free) => return Ok(free),
                Err(_) => drop(self.exhausted.insert(key.clone())),
            }
        }
        Err(format!("{} {key}", tr("no citekey is free for", "aucune clé de citation libre pour")))
    }
}

/// The notes no record took: doubles of one that was taken, or notes whose item is gone from the library.
fn report_left_over(records: &[Record], notes: &Catalog, m: &Matches, whole: bool, report: &mut ImportReport) {
    let items: HashMap<String, usize> =
        records.iter().enumerate().filter_map(|(i, r)| Some((zotero_id(r)?, i))).collect();
    for (note, _) in notes.notes.iter().zip(&m.of_note).filter(|(_, record)| record.is_none()) {
        let Some(item) = note.personal_item() else { continue };
        let kept = items.get(item).and_then(|i| Some((&records[*i], m.of_record[*i]?.0)));
        if let Some((record, kept)) = kept {
            report.duplicate_notes.push(DuplicateNote {
                note: note.note.path.clone(),
                kept: notes.notes[kept].note.path.clone(),
                citekey: record.citekey.as_ref().unwrap_or(&record.label).clone(),
            });
        } else if whole {
            report.missing_from_export.push(note.note.path.clone());
        }
    }
}

/// The new path of a note whose name is not the citekey of its record, if it can take it.
fn rename(
    record: &Record,
    note: &VaultNote,
    wanted: bool,
    names: &mut Names,
    report: &mut ImportReport,
) -> Option<VaultPath> {
    let citekey = record.citekey.as_ref().filter(|key| low(key) != low(note.path.stem()))?;
    let (mut reason, mut to) = (None, None);
    if wanted {
        if safe_filename(citekey) != *citekey {
            reason = Some(tr("has characters a filename can't", "a des caractères interdits dans un nom de fichier"));
        } else if names.files.contains(&low(citekey)) {
            reason = Some(tr("a note with that name exists", "une note porte déjà ce nom"));
        } else {
            to = note.path.parent().join(&format!("{citekey}.md")).ok();
        }
    }
    if to.is_some() {
        names.files.insert(low(citekey));
    }
    let change = KeyChange { note: note.path.clone(), citekey: citekey.clone(), renamed: to.is_some(), reason };
    report.key_changes.push(change);
    to
}

/// The path and the citekey of the note to create for a record; `None` when none is, which the report says.
fn new_note(
    record: &Record,
    notes: &Catalog,
    naming: &Naming,
    folder: &VaultPath,
    o: &ImportOptions,
    names: &mut Names,
    report: &mut ImportReport,
) -> Result<Option<(VaultPath, String)>, LibraryError> {
    let citekey = match record.citekey.as_ref().or(record.zotero_key.as_ref()) {
        Some(key) => key.clone(),
        None => match names.free(naming.citekey(record)?) {
            Ok(key) => key,
            Err(why) => {
                report.diagnostics.push(Diagnostic::new(&record.label, why));
                report.not_created.push(record.label.clone());
                return Ok(None);
            }
        },
    };
    let double = notes.titled(&record.data.title).iter().map(|note| &notes.notes[*note]);
    if let Some(double) = double.into_iter().find(|note| note.same_work(&record.data) != Some(false)) {
        let (title, note) = (record.data.title.clone(), double.note.path.clone());
        report.duplicate_records.push(DuplicateRecord { citekey, title, note });
        return Ok(None);
    }
    // The key stays whole in its property, whatever the file name must give up.
    let marked = citekey.replace(|c: char| c.is_control() || r#"\/:*?"<>|#^[]"#.contains(c), "_");
    let name = safe_filename(&marked);
    if !o.choices.create_missing || name.is_empty() || names.files.contains(&low(&name)) {
        report.not_created.push(citekey);
        return Ok(None);
    }
    let path = folder.join(&format!("{name}.md"))?;
    names.files.insert(low(&name));
    names.keys.insert(low(&citekey));
    Ok(Some((path, citekey)))
}
