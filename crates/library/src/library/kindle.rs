//! Taking a note of the Kindle Highlights plugin into the reference for the same book.

use logic::{front, path::VaultPath};

use super::{Exclusive, Properties, after, edit::with_properties};
use crate::{duplicates::split_note, traits::LibraryError};

/// The property older versions of that plugin nest theirs under.
const NESTED: &str = "kindle-sync";

/// The lines of a property that holds others, as they are written. A property value cannot hold them, and
/// the Kindle plugin would no longer find its note by a text made of them.
fn nested_lines<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let yaml = &text[front::block(text)?];
    let mut at = 0;
    let mut start = None;
    for line in yaml.split_inclusive('\n') {
        let own = line.starts_with([' ', '\t']) || line.trim().is_empty();
        match start {
            Some(start) if !own => return Some(&yaml[start..at]),
            None if line.trim_end().strip_suffix(':') == Some(name) => start = Some(at),
            _ => {}
        }
        at += line.len();
    }
    start.map(|start| &yaml[start..])
}

/// `text` with these lines at the end of its properties; as it is when they would not read back the same.
fn with_lines(text: &str, lines: &str, name: &str) -> String {
    let Some(at) = front::block(text) else { return text.to_string() };
    let end = if text[at.clone()].contains("\r\n") { "\r\n" } else { "\n" };
    let lines: String = lines.lines().map(|line| format!("{line}{end}")).collect();
    let out = format!("{}{lines}{}", &text[..at.end], &text[at.end..]);
    let whole = front::front_matter_problem(&out).is_none() && front::get_property(&out, name).is_some();
    if whole { out } else { text.to_string() }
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
        let nested = nested_lines(&text, NESTED);
        self.edit_text(reference, |now| {
            let mut out = now.to_string();
            if let Some(lines) = nested.filter(|_| !front::properties(now).iter().any(|(name, _)| name == NESTED)) {
                Properties::of(now)?;
                // Without any property there is no block to put the lines in.
                if front::block(now).is_none() {
                    out = format!("---\n---\n{now}");
                }
                out = with_lines(&out, lines, NESTED);
            }
            let kept = |name: &str| name.starts_with("kindle-") && !(name == NESTED && nested.is_some());
            let mut take = with_properties(|p| {
                theirs.iter().filter(|(name, _)| kept(name)).for_each(|(name, value)| p.set(name, value.clone()));
                Ok(())
            });
            let out = take(&out)?;
            let (properties, body) = split_note(&out);
            Ok(add_highlights(body, highlights).map_or_else(|| out.clone(), |body| format!("{properties}{body}")))
        })?;
        // Highlights synced since they were read would go to the trash unseen.
        let done = logic::lang::tr("The highlights are in the reference:", "Les surlignages sont dans la référence :");
        let copied = |e| after(&format!("{done} {reference}."), e);
        self.trash_unchanged(kindle, &text).map_err(|e| match e {
            LibraryError::Changed(_) | LibraryError::Cancelled => e,
            e => copied(e),
        })?;
        let folder = kindle.parent();
        if !self.is_reference(kindle) || reference.parent() == folder {
            return Ok(reference.clone());
        }
        self.move_to(reference, &folder, reference.stem()).map_err(copied)
    }
}
