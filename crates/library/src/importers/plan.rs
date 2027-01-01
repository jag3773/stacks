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
    pub find_attachment: &'a dyn Fn(&str) -> Option<VaultPath>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlannedUpdate {
    pub note: VaultPath,
    pub record: Record,
    pub extras: Extras,
    pub matched_by: MatchedBy,
    pub repaired: Option<Repaired>,
    pub rename_to: Option<VaultPath>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlannedCreate {
    pub path: VaultPath,
    pub record: Record,
    pub extras: Extras,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportPlan {
    pub source: String,
    pub updates: Vec<PlannedUpdate>,
    pub creates: Vec<PlannedCreate>,
    pub report: ImportReport,
}

struct Naming<'a>(&'a str);

impl Naming<'_> {
    fn citekey(&self, r: &Record) -> Result<String, LibraryError> {
        let input = CitekeyInput { title: &r.data.title, authors: &r.data.family_names, year: r.data.year };
        generate_citekey(&input, self.0)
    }
}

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

struct Names {
    files: HashSet<String>,
    keys: HashSet<String>,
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
