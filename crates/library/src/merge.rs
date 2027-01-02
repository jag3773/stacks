mod combine;
mod links;
mod mention;
mod messages;

use std::collections::BTreeSet;

use logic::{lang::tr, path::VaultPath};

use crate::{
    duplicates::{PropertyChange, PropertyConflict},
    js::trim,
    library::{Exclusive, Library, Properties},
    properties::PropertyKey::Citekey,
    text::as_text,
    traits::LibraryError,
};
use combine::combine;
use links::{links_to, repoint, same};

#[derive(Clone, Debug, PartialEq)]
pub struct MergePlan {
    pub keep: VaultPath,
    pub drop: VaultPath,
    pub changes: Vec<PropertyChange>,
    pub conflicts: Vec<PropertyConflict>,
    pub take: Vec<PropertyConflict>,
    pub annotations_copied: bool,
    pub paragraphs_added: usize,
    pub links: Vec<(VaultPath, usize)>,
    pub drop_citekey: String,
    pub drop_text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeOutcome {
    pub merged: usize,
    pub planned: usize,
    pub links_changed: usize,
    pub files_changed: usize,
    pub stopped: Option<LibraryError>,
}

pub fn plan_merge(library: &Library, keep: &VaultPath, drop: &VaultPath) -> Result<MergePlan, LibraryError> {
    assert_two(keep, drop)?;
    let drop_text = library.vault().read(drop)?;
    let combined = combine(library, keep, &library.vault().read(keep)?, drop, &drop_text, &[])?;
    Ok(MergePlan {
        keep: keep.clone(),
        drop: drop.clone(),
        changes: combined.changes,
        conflicts: combined.conflicts,
        take: Vec::new(),
        annotations_copied: combined.annotations_copied,
        paragraphs_added: combined.paragraphs_added,
        links: sources(library, keep, drop)?,
        drop_citekey: trim(&as_text(Properties::of(&drop_text)?.get(&library.prop(Citekey)))).to_string(),
        drop_text,
    })
}

pub fn merge(library: &Exclusive, plans: &[MergePlan]) -> MergeOutcome {
    let mut out = MergeOutcome { planned: plans.len(), ..MergeOutcome::default() };
    let mut seen: Vec<String> = plans.iter().map(|plan| plan.drop_text.clone()).collect();
    for at in 0..plans.len() {
        if let Err(e) = merge_one(library, plans, at, &mut seen, &mut out) {
            out.stopped = Some(e);
            break;
        }
        out.merged += 1;
    }
    out
}

fn merge_one(
    library: &Exclusive,
    plans: &[MergePlan],
    at: usize,
    seen: &mut [String],
    out: &mut MergeOutcome,
) -> Result<(), LibraryError> {
    let MergePlan { keep, drop, take, .. } = &plans[at];
    assert_two(keep, drop)?;
    library.assert_active()?;
    let vault = library.vault();
    let missing = [keep, drop].into_iter().find(|note| !vault.exists(note));
    if let Some(note) = missing {
        return Err(LibraryError::NotFound(note.clone()));
    }
    let drop_text = vault.read(drop)?;
    if drop_text != seen[at] {
        let why = tr(
            "{} changed since the preview. Nothing was merged; review the merge again.",
            "{} a changé depuis l'aperçu. Rien n'a été fusionné ; vérifiez de nouveau la fusion.",
        );
        return Err(LibraryError::Invalid(why.replace("{}", drop.stem())));
    }
    let mut sources = sources(library, keep, drop)?;
    sources.retain(|(file, _)| !same(file, keep));

    let mut count = 0;
    let kept = library.edit_text(keep, |text| {
        let combined = combine(library, keep, text, drop, &drop_text, take)?;
        count = combined.links;
        Ok(combined.text)
    })?;
    if kept && count > 0 {
        out.links_changed += count;
        out.files_changed += 1;
    }

    let mut finish = || {
        relink_all(library, plans, at, &mut sources, seen, out)?;
        library.trash_unchanged(drop, &drop_text)
    };
    finish().map_err(|e| messages::unfinished(keep, drop, sources.len(), e))
}

fn sources(library: &Library, keep: &VaultPath, drop: &VaultPath) -> Result<Vec<(VaultPath, usize)>, LibraryError> {
    let sources = links_to(library, drop)?;
    for (file, _) in &sources {
        repoint(library, &library.vault().read(file)?, file, drop, keep)?;
    }
    Ok(sources)
}

fn relink_all(
    library: &Exclusive,
    plans: &[MergePlan],
    at: usize,
    sources: &mut Vec<(VaultPath, usize)>,
    seen: &mut [String],
    out: &mut MergeOutcome,
) -> Result<(), LibraryError> {
    let MergePlan { keep, drop, .. } = &plans[at];
    let mut done = BTreeSet::new();
    for _ in 0..4 {
        while let Some((file, _)) = sources.first() {
            let (mut count, mut texts) = (0, (String::new(), String::new()));
            let changed = library.edit_text(file, |text| {
                let (new, links) = repoint(library, text, file, drop, keep)?;
                count = links;
                texts = (text.to_string(), new.clone());
                Ok(new)
            })?;
            if changed {
                out.links_changed += count;
                out.files_changed += usize::from(done.insert(file.clone()));
                let (before, after) = texts;
                let later = plans.iter().position(|plan| same(&plan.drop, file));
                if let Some(later) = later.filter(|later| seen[*later] == before) {
                    seen[later] = after;
                }
            }
            sources.remove(0);
        }
        *sources = links_to(library, drop)?;
        if sources.is_empty() {
            return Ok(());
        }
    }
    Err(LibraryError::Changed(sources[0].0.clone()))
}

fn assert_two(keep: &VaultPath, drop: &VaultPath) -> Result<(), LibraryError> {
    if !same(keep, drop) {
        return Ok(());
    }
    let why = tr("A note cannot be merged into itself", "Une note ne peut pas être fusionnée avec elle-même");
    Err(LibraryError::Invalid(why.to_string()))
}
