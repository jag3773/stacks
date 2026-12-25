//! Taking a note of the Kindle Highlights plugin into the reference for the same book.

use logic::{front, lang::tr, path::VaultPath};

use super::{Exclusive, Properties, after, cannot_carry, edit::with_properties};
use crate::{duplicates::split_note, traits::LibraryError};

/// `text` with a property of the Kindle note as it is written there, for one that holds others: no property
/// value can hold it, and the Kindle plugin would not find its note by a text made of it.
fn with_lines(text: &str, name: &str, lines: &str, kindle: &VaultPath) -> Result<String, LibraryError> {
    if front::nested_lines(text, name).is_some_and(|has| has.lines().eq(lines.lines())) {
        return Ok(text.to_string());
    }
    front::add_lines(&front::remove_property(text, name), name, lines).ok_or_else(|| cannot_carry(name, kindle))
}

impl Exclusive<'_> {
    /// Gives a reference the highlights of a Kindle note and the properties its plugin finds it by, then
    /// sends the Kindle note to the trash. `add_highlights` makes the new body from the reference's and the
    /// Kindle note's, `None` when nothing is new.
    ///
    /// The reference moves into the Kindle note's folder, the only place that plugin looks, unless it would
    /// leave the references folder. It gives the reference's path.
    pub fn adopt_kindle_note(
        &self,
        kindle: &VaultPath,
        reference: &VaultPath,
        add_highlights: impl Fn(&str, &str) -> Option<String>,
    ) -> Result<VaultPath, LibraryError> {
        let text = self.vault().read(kindle)?;
        let (theirs, highlights) = (Properties::of(&text)?, split_note(&text).1);
        let own = |name: &str| name.starts_with("kindle-");
        let (nested, plain): (Vec<_>, Vec<_>) = theirs
            .iter()
            .filter(|(name, _)| own(name))
            .map(|(name, value)| (name, value, front::nested_lines(&text, name)))
            .partition(|(_, _, lines)| lines.is_some());
        self.edit_text(reference, |now| {
            // What cannot be edited says why.
            Properties::of(now)?;
            let mut out = now.to_string();
            for (name, lines) in nested.iter().filter_map(|(name, _, lines)| Some((name, (*lines)?))) {
                out = with_lines(&out, name, lines, kindle)?;
            }
            let mut take = with_properties(|p| {
                plain.iter().for_each(|(name, value, _)| p.set(name, (*value).clone()));
                Ok(())
            });
            let out = take(&out)?;
            let (properties, body) = split_note(&out);
            Ok(add_highlights(body, highlights).map_or_else(|| out.clone(), |body| format!("{properties}{body}")))
        })?;
        // The Kindle note goes last, and only as it was read: until then, all this can be done again.
        let copied = |to: &VaultPath, e| {
            let done = tr("The highlights are in the reference:", "Les surlignages sont dans la référence :");
            after(&format!("{done} {to}."), e)
        };
        let trash = |to: &VaultPath| {
            self.trash_unchanged(kindle, &text).map_err(|e| match e {
                LibraryError::Changed(_) | LibraryError::Cancelled => e,
                e => copied(to, e),
            })
        };
        let folder = kindle.parent();
        if !self.is_reference(kindle) || reference.parent() == folder {
            return trash(reference).map(|()| reference.clone());
        }
        // Its place is the one the reference takes: it has to leave first.
        let in_the_way = folder.join(reference.name())?.fold_key() == kindle.fold_key();
        if in_the_way {
            trash(reference)?;
        }
        let moved = self.move_to(reference, &folder, reference.stem()).map_err(|e| copied(reference, e))?;
        if !in_the_way {
            trash(&moved)?;
        }
        Ok(moved)
    }
}
