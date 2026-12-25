//! The text of the kept note once it has all that only the other has.

use logic::{front, path::VaultPath};

use super::links::{assert_linkable, leads_to, relink_note, repoint, same};
use crate::{
    duplicates::{
        ChangeKind, MergeOptions, PropertyChange, PropertyConflict, conflicts, merge_body, merge_properties, split_note,
    },
    library::{Library, Properties, cannot_carry, filled, unlink},
    links::{FoundLink, find_links},
    properties::PropertyKey::{Attachments, Citekey, Collections},
    traits::LibraryError,
};

pub(super) struct Combined {
    pub text: String,
    pub changes: Vec<PropertyChange>,
    pub conflicts: Vec<PropertyConflict>,
    pub annotations_copied: bool,
    pub paragraphs_added: usize,
    /// How many more of its links lead to the kept note than before.
    pub links: usize,
}

/// Puts two notes in one text. The links between them are changed before they are compared, so that doing it
/// again on the result adds nothing. `take`: the values of the other note the user chose over those of the kept one.
pub(super) fn combine(
    library: &Library,
    keep: &VaultPath,
    keep_text: &str,
    drop: &VaultPath,
    drop_text: &str,
    take: &[PropertyConflict],
) -> Result<Combined, LibraryError> {
    let settings = library.settings();
    let (mine, _) = repoint(library, keep_text, keep, drop, keep)?;
    // A link of the other note may lead elsewhere from the folder of the kept one: it is then written so
    // that it does not.
    let own = library.link_path(keep, keep, false);
    let to_drop = |l: &FoundLink| leads_to(library, l, drop).is_some_and(|to| same(&to, drop));
    if find_links(drop_text).iter().any(to_drop) {
        assert_linkable(&own)?;
    }
    let (theirs, _) = relink_note(drop_text, drop, |l| {
        let to = leads_to(library, l, drop)?;
        if same(&to, drop) {
            return Some(own.clone());
        }
        let moved = leads_to(library, l, keep).as_ref() != Some(&to);
        moved.then(|| library.link_path(&to, keep, false))
    })?;

    let old = Properties::of(&mine)?;
    let mut given = Properties::of(&theirs)?;
    move_legacy_pdf(library, &old, &mut given);
    let lists = [settings.prop(Collections), settings.prop(Attachments), "tags", "aliases"];
    let options = MergeOptions { list_properties: &lists, skip: &[settings.prop(Citekey)] };
    let changes = merge_properties(&old, &given, &options);
    // One that holds other properties is not a value to choose.
    let nested = |c: &PropertyConflict| [&mine, &theirs].iter().any(|t| front::nested_lines(t, &c.property).is_some());
    let mut conflicts = conflicts(&old, &given, &options);
    conflicts.retain(|c| !nested(c));
    let mut new = old.clone();
    // One taken already, by a merge stopped before its end, no longer differs.
    for now in conflicts.iter().filter(|now| take.iter().any(|t| t.property == now.property)) {
        if !take.iter().any(|t| t.property == now.property && t.kept == now.kept) {
            return Err(LibraryError::Changed(keep.clone()));
        }
        new.set(&now.property, now.other.clone());
    }
    let mut nested = Vec::new();
    for c in &changes {
        // A property that holds others is not a value: its lines are carried as they are.
        match front::nested_lines(&theirs, &c.property).filter(|_| c.kind == ChangeKind::Fill) {
            Some(lines) => {
                new.remove(&c.property);
                nested.push((&c.property, lines));
            }
            None => new.set(&c.property, c.value.clone()),
        }
    }
    let mut text = new.write(&old, &mine)?;
    for (name, lines) in nested {
        text = front::add_lines(&text, name, lines).ok_or_else(|| cannot_carry(name, drop))?;
    }

    let (properties, body) = split_note(&text);
    let merged = merge_body(body, split_note(&theirs).1, drop.stem(), &settings.annotations_heading);
    // Properties that end the file may lack the end of their last line.
    let open = !properties.is_empty() && !properties.ends_with('\n') && !merged.body.is_empty();
    let text = format!("{properties}{}{}", if open { "\n" } else { "" }, merged.body);
    let to_keep = |text: &str| {
        let links = find_links(text);
        links.iter().filter(|l| leads_to(library, l, keep).is_some_and(|to| same(&to, keep))).count()
    };
    let links = to_keep(&text).saturating_sub(to_keep(keep_text));
    let (annotations_copied, paragraphs_added) = (merged.annotations_copied, merged.paragraphs_added);
    Ok(Combined { text, changes, conflicts, annotations_copied, paragraphs_added, links })
}

/// The older PDF property of the other note becomes one of its attachments. Copied as it is, it would come
/// before those of the kept note and take the place of its PDF, whose annotations the next extraction would
/// replace.
fn move_legacy_pdf(library: &Library, mine: &Properties, theirs: &mut Properties) {
    let settings = library.settings();
    let legacy = &settings.legacy_pdf_property;
    if filled(theirs.get(legacy)).is_empty() {
        return;
    }
    let mut list = filled(theirs.get(legacy));
    let others = filled(theirs.get(settings.prop(Attachments))).into_iter();
    list.extend(others.filter(|v| !list.iter().any(|l| unlink(l) == unlink(v))).collect::<Vec<_>>());
    let has = library.attachment_values(mine);
    list.retain(|v| !has.iter().any(|h| unlink(h) == unlink(v)));
    theirs.remove(legacy);
    theirs.set(settings.prop(Attachments), list.into());
}
