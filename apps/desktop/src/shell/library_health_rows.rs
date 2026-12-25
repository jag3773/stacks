//! The lines of the library's health page: what the check found, in words, and what to do about each.

use ::library::{
    duplicates::{DuplicateGroup, shown_reason},
    health::HealthReport,
};
use logic::lang::{number, tr};
use store::VaultPath;

/// What the button of a line does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Open(VaultPath),
    Complete(VaultPath),
    /// A citekey, or another one.
    Citekey(VaultPath),
    /// The name its citekey gives it.
    Rename(VaultPath, String),
    /// Its attachments, reviewed.
    Repair(VaultPath),
    Refresh(VaultPath),
    Merge(DuplicateGroup),
    /// Another status than this one.
    Status(VaultPath, String),
}

pub(super) struct Row {
    pub(super) text: String,
    pub(super) acts: Vec<(String, Act)>,
}

pub(super) struct Section {
    pub(super) key: &'static str,
    pub(super) name: &'static str,
    pub(super) rows: Vec<Row>,
}

fn open(file: &VaultPath) -> (String, Act) {
    (tr("Open", "Ouvrir").into(), Act::Open(file.clone()))
}

fn repair(note: &VaultPath) -> (String, Act) {
    (tr("Repair", "Réparer").into(), Act::Repair(note.clone()))
}

fn refresh(note: &VaultPath) -> (String, Act) {
    (tr("Look up again", "Rechercher à nouveau").into(), Act::Refresh(note.clone()))
}

fn row(text: String, acts: Vec<(String, Act)>) -> Row {
    Row { text, acts }
}

/// What was found, by kind, the kinds without anything left out.
pub(super) fn sections(r: &HealthReport) -> Vec<Section> {
    let complete = |note: &VaultPath| (tr("Complete", "Compléter").to_string(), Act::Complete(note.clone()));
    let citekey = |note: &VaultPath, label: &str| (label.to_string(), Act::Citekey(note.clone()));
    let mut out = Vec::new();
    let mut add = |key, name, rows: Vec<Row>| {
        if !rows.is_empty() {
            out.push(Section { key, name, rows });
        }
    };
    let broken =
        r.broken_properties.iter().map(|(note, why)| row(format!("{} · {why}", note.stem()), vec![open(note)]));
    add("broken", tr("Properties that cannot be read", "Propriétés illisibles"), broken.collect());
    let groups = r.duplicates.iter().map(|group| {
        let names: Vec<&str> = group.paths.iter().map(|path| path.stem()).collect();
        let mut why: Vec<String> = group.pairs.iter().flat_map(|pair| &pair.reasons).map(shown_reason).collect();
        why.dedup();
        let review = (tr("Review and merge", "Examiner et fusionner").to_string(), Act::Merge(group.clone()));
        row(format!("{} · {}", names.join(", "), why.join(", ")), vec![review])
    });
    add("duplicates", tr("Duplicate references", "Références en double"), groups.collect());
    let missing = r.missing_citekey.iter().map(|note| {
        let make = citekey(note, tr("Make a citekey", "Créer une clé"));
        row(note.stem().into(), vec![open(note), complete(note), make])
    });
    add("no-citekey", tr("Without a citekey", "Sans clé de citation"), missing.collect());
    let shared = r.duplicate_citekeys.iter().map(|shared| {
        let acts = shared.paths.iter().flat_map(|note| {
            let (new, name) = (tr("New citekey for", "Nouvelle clé pour"), note.stem());
            [(format!("{} {name}", tr("Open", "Ouvrir")), open(note).1), citekey(note, &format!("{new} {name}"))]
        });
        let names: Vec<&str> = shared.paths.iter().map(|path| path.stem()).collect();
        row(format!("{} · {}", shared.citekey, names.join(", ")), acts.collect())
    });
    add("same-citekey", tr("Same citekey in several notes", "Même clé dans plusieurs notes"), shared.collect());
    let misnamed = r.filename_mismatch.iter().map(|m| {
        let label = format!("{} {}", tr("Rename to", "Renommer en"), m.expected);
        let text = format!("{} · {} {}", m.path.stem(), tr("its citekey is", "sa clé est"), m.citekey);
        row(text, vec![open(&m.path), (label, Act::Rename(m.path.clone(), m.expected.clone()))])
    });
    add("misnamed", tr("Not named after the citekey", "Nom différent de la clé"), misnamed.collect());
    let lost = r.unresolved_attachments.iter().map(|lost| {
        let mut acts = vec![open(&lost.path)];
        let could = lost.candidate.as_ref().map(|file| {
            acts.push(repair(&lost.path));
            format!(" · {} {}", tr("could be", "pourrait être"), file.name())
        });
        row(format!("{} · {}{}", lost.path.stem(), lost.value, could.unwrap_or_default()), acts)
    });
    add("lost", tr("Attachments not found", "Pièces jointes introuvables"), lost.collect());
    let orphans = r.orphan_attachments.iter().map(|orphan| {
        let mut acts = vec![open(&orphan.path)];
        let of = orphan.candidate_note.as_ref().map(|note| {
            acts.push(repair(note));
            format!(" · {} {}", tr("could be of", "pourrait être de"), note.stem())
        });
        row(format!("{}{}", orphan.path, of.unwrap_or_default()), acts)
    });
    add("orphans", tr("Files that no reference links to", "Fichiers sans référence"), orphans.collect());
    let legacy = r.legacy_pdf.iter();
    let legacy = legacy.map(|(note, value)| row(format!("{} · {value}", note.stem()), vec![open(note), repair(note)]));
    add("legacy", tr("PDFs in the older property", "PDF dans l'ancienne propriété"), legacy.collect());
    let stale = r.stale.iter().map(|stale| {
        let days = number(stale.days.max(0) as usize);
        let text =
            format!("{} · {} {} {days} {}", stale.path.stem(), stale.status, tr("for", "depuis"), tr("days", "jours"));
        let change = tr("Change the status", "Changer le statut").to_string();
        row(text, vec![open(&stale.path), (change, Act::Status(stale.path.clone(), stale.status.clone()))])
    });
    add("stale", tr("Same status for a long time", "Même statut depuis longtemps"), stale.collect());
    let untyped = r.missing_type.iter().map(|note| row(note.stem().into(), vec![open(note), refresh(note)]));
    add("no-type", tr("Without a type", "Sans type"), untyped.collect());
    let unknown = r.unknown_type.iter().map(|(note, kind)| row(format!("{} · {kind}", note.stem()), vec![open(note)]));
    add("unknown-type", tr("Unknown type", "Type inconnu"), unknown.collect());
    let fields = r.missing_fields.iter().map(|m| {
        let text = format!("{} · {} : {}", m.path.stem(), m.kind, m.fields.join(", "));
        row(text, vec![open(&m.path), refresh(&m.path)])
    });
    add("fields", tr("Properties missing for the type", "Propriétés manquantes pour le type"), fields.collect());
    out
}
