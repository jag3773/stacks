//! Links to files that lead nowhere, files no note links to, and how each could be repaired.

use std::collections::{HashMap, HashSet};

use logic::path::VaultPath;

use super::{AttachmentRepair, BrokenAttachment, HealthAttachment, HealthFile, HealthNote, HealthReport, Orphan};
use crate::{attachments::extension_of, duplicates::first, library::unlink};

/// The files under their name in lower case.
type ByName<'a> = HashMap<String, Vec<&'a HealthFile>>;

/// The names in lower case of a file of this format named after the note.
fn names(n: &HealthNote, extension: &str) -> HashSet<String> {
    n.attachment_names.iter().map(|name| format!("{name}.{extension}").to_lowercase()).collect()
}

/// The one file of this format named after the note, those of the attachments folder first. `None` when
/// several could be.
fn candidate<'a>(n: &HealthNote, extension: &str, files: &ByName<'a>) -> Option<&'a VaultPath> {
    if extension.is_empty() {
        return None;
    }
    let found: Vec<_> = names(n, extension).iter().filter_map(|name| files.get(name)).flatten().copied().collect();
    let filed: Vec<_> = found.iter().filter(|f| f.in_attachments).copied().collect();
    match if filed.is_empty() { found } else { filed }[..] {
        [only] => Some(&only.path),
        _ => None,
    }
}

fn extension(a: &HealthAttachment) -> String {
    a.resolves_to.as_ref().map_or_else(|| extension_of(unlink(&a.value)), VaultPath::extension)
}

/// Fills the attachments, the older PDF property and the repairs of a report. The notes and the files are
/// in path order.
pub(super) fn check(notes: &[HealthNote], files: &[HealthFile], citekey: &str, r: &mut HealthReport) {
    let mut by_name = ByName::new();
    for file in files {
        by_name.entry(file.path.name().to_lowercase()).or_default().push(file);
    }
    let has_key = |n: &HealthNote| n.properties.as_ref().is_ok_and(|p| !first(p.get(citekey)).is_empty());
    for n in notes.iter().filter(|n| n.properties.is_ok()) {
        broken_links(n, has_key(n), &by_name, r);
    }
    let linked: HashSet<&VaultPath> = notes.iter().flat_map(|n| &n.linked).collect();
    let repaired: HashSet<VaultPath> = r.repairs.iter().filter_map(|repair| repair.file.clone()).collect();
    for file in files.iter().filter(|f| f.in_attachments && !linked.contains(&f.path)) {
        let (name, ext) = (file.path.name().to_lowercase(), file.path.extension());
        let owns = |n: &&HealthNote| {
            has_key(n) && !n.attachments.iter().any(|a| extension(a) == ext) && names(n, &ext).contains(&name)
        };
        let mut owners = notes.iter().filter(owns);
        let owner = owners.next().filter(|_| owners.next().is_none());
        r.orphan_attachments.push(Orphan { path: file.path.clone(), candidate_note: owner.map(|n| n.path.clone()) });
        let Some(owner) = owner.filter(|_| !repaired.contains(&file.path)) else { continue };
        if candidate(owner, &ext, &by_name) == Some(&file.path) {
            // The move of the older property goes along, so that the note is changed once.
            let moves = |x: &AttachmentRepair| x.note == owner.path && x.legacy.is_some() && x.file.is_none();
            let legacy = r.repairs.iter().position(moves).and_then(|at| r.repairs.remove(at).legacy);
            let (note, file) = (owner.path.clone(), Some(file.path.clone()));
            r.repairs.push(AttachmentRepair { note, file, previous: None, legacy });
        }
    }
    r.repairs.sort_by(|a, b| a.note.cmp(&b.note));
}

/// The links of a note that lead nowhere, and the file each could lead to.
fn broken_links(n: &HealthNote, has_key: bool, files: &ByName, r: &mut HealthReport) {
    let mut legacy = n.legacy_pdf.clone();
    r.legacy_pdf.extend(legacy.clone().map(|value| (n.path.clone(), value)));
    let mut linked: HashSet<&VaultPath> = n.attachments.iter().filter_map(|a| a.resolves_to.as_ref()).collect();
    for a in n.attachments.iter().filter(|a| a.resolves_to.is_none()) {
        // A file the note has already repairs nothing.
        let found = candidate(n, &extension(a), files).filter(|file| has_key && !linked.contains(file));
        let (path, value) = (n.path.clone(), a.value.clone());
        r.unresolved_attachments.push(BrokenAttachment { path, value, candidate: found.cloned() });
        if let Some(file) = found.filter(|file| linked.insert(file)) {
            // The older property moves with the first repair of the note.
            let (note, file, previous) = (n.path.clone(), Some(file.clone()), Some(a.value.clone()));
            r.repairs.push(AttachmentRepair { note, file, previous, legacy: legacy.take() });
        }
    }
    if legacy.is_some() {
        r.repairs.push(AttachmentRepair { note: n.path.clone(), legacy, ..AttachmentRepair::default() });
    }
}
