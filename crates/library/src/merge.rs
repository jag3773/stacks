//! Merging a duplicate into the note that is kept.
//!
//! The order is what makes it safe. Everything is read first. Then the kept note takes, in one write, all
//! that only the other has; then each link to the other leads to the kept note; and only then does the
//! other go to the trash. Stopped anywhere, nothing is lost and every link leads somewhere, and the same
//! merge done again ends it: it finds in the kept note what it already put there.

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

/// What merging one note into another will do, for the preview.
#[derive(Clone, Debug, PartialEq)]
pub struct MergePlan {
    pub keep: VaultPath,
    pub drop: VaultPath,
    /// What the properties of the kept note gain.
    pub changes: Vec<PropertyChange>,
    /// The properties where they disagree. The kept note's values stay, but for those in `take`.
    pub conflicts: Vec<PropertyConflict>,
    /// Those of `conflicts` where the user chose the other's value.
    pub take: Vec<PropertyConflict>,
    /// The kept note has no annotations and takes the other's.
    pub annotations_copied: bool,
    /// How many paragraphs only the other has.
    pub paragraphs_added: usize,
    /// The notes with links to the other, and how many each has.
    pub links: Vec<(VaultPath, usize)>,
    /// The citekey of the other: citations of it in drafts are not changed.
    pub drop_citekey: String,
    /// The other's text as the preview shows it. The merge stops if it is no longer this one: it would go to
    /// the trash with changes nobody saw.
    pub drop_text: String,
}

/// What a series of merges did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeOutcome {
    /// How many notes were merged, of how many.
    pub merged: usize,
    pub planned: usize,
    /// The links that lead to the kept note since: those pointed at it, and those in the text it gained.
    pub links_changed: usize,
    pub files_changed: usize,
    /// Why the series ended early. It says what was done of the merge it stopped in.
    pub stopped: Option<LibraryError>,
}

/// What merging `drop` into `keep` would change. It only reads.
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

/// Does the merges one after the other, and stops at the first that fails. Each works on the kept note as it
/// is by then. A group is merged in one call: a merge may change a link in a note merged later, and only
/// here is that told from an edit of the user.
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

/// The merge number `at`. `seen` is the text each note to drop should have now: the one the user saw, but
/// for the links changed here.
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

    // From here on the kept note has everything: an error says so.
    let mut finish = || {
        relink_all(library, plans, at, &mut sources, seen, out)?;
        // Saved since it was copied, it would take the change to the trash: it then stays.
        library.trash_unchanged(drop, &drop_text)
    };
    finish().map_err(|e| messages::unfinished(keep, drop, sources.len(), e))
}

/// The notes with links to the one to drop, once it is known that each of these can be changed: found out half
/// way, one that cannot would leave the merge undone for good.
fn sources(library: &Library, keep: &VaultPath, drop: &VaultPath) -> Result<Vec<(VaultPath, usize)>, LibraryError> {
    let sources = links_to(library, drop)?;
    for (file, _) in &sources {
        repoint(library, &library.vault().read(file)?, file, drop, keep)?;
    }
    Ok(sources)
}

/// Points every link to the note to drop at the kept one, starting with those in `sources`, which keeps the
/// notes not done yet. Then it looks again until there is none: another program may have written one.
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
                // Only a text the user saw stays seen once its links are changed.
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

/// A note merged into itself would only go to the trash.
fn assert_two(keep: &VaultPath, drop: &VaultPath) -> Result<(), LibraryError> {
    if !same(keep, drop) {
        return Ok(());
    }
    let why = tr("A note cannot be merged into itself", "Une note ne peut pas être fusionnée avec elle-même");
    Err(LibraryError::Invalid(why.to_string()))
}
