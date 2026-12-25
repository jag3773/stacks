//! Links of properties: which file one reaches, and how one is written.

use std::sync::Arc;

use logic::{front::PropertyValue, path::VaultPath};

use super::{Library, Properties};
use crate::{
    attachments::pick_main,
    js::{is_space, trim},
    properties::PropertyKey,
    text::as_text,
    traits::VaultAccess,
};

/// Which file a link reaches. The app answers from its index.
pub trait LinkResolver: Send + Sync {
    /// The file `link` reaches from the note `from`: a path or a name, without brackets, alias or heading.
    fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath>;
    /// Another file than `file` has its name, in another folder: a link needs the path.
    fn shares_name(&self, file: &VaultPath) -> bool;
    /// Every name a link can reach the note by: its own and its aliases, as they are on the disk now. `None` when
    /// that is not known: only `resolve` then tells.
    fn names_of(&self, _note: &VaultPath) -> Option<Vec<String>> {
        None
    }
}

/// Links resolved by going through every file of the vault, for a vault without an index. In order: the
/// file at this very path; one whose path ends so, in the note's folder first, then the shortest.
pub struct VaultLinks(Arc<dyn VaultAccess>);

impl VaultLinks {
    pub fn new(vault: Arc<dyn VaultAccess>) -> VaultLinks {
        VaultLinks(vault)
    }

    fn files(&self) -> Vec<VaultPath> {
        self.0.list(&VaultPath::root()).unwrap_or_default()
    }
}

impl LinkResolver for VaultLinks {
    fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath> {
        let key = VaultPath::new(link.trim_start_matches('/')).ok().filter(|p| !p.is_root())?.fold_key();
        let keys = [format!("{key}.md"), key];
        let ends = keys.clone().map(|key| format!("/{key}"));
        let named = self.files().into_iter().filter_map(|file| {
            let path = file.fold_key();
            let whole = keys.contains(&path);
            (whole || ends.iter().any(|end| path.ends_with(end))).then(|| {
                let near = file.parent() == from.parent();
                ((!whole, !near, path.matches('/').count(), path.chars().count()), file)
            })
        });
        named.min().map(|(_, file)| file)
    }

    fn shares_name(&self, file: &VaultPath) -> bool {
        let name = |p: &VaultPath| p.name().to_lowercase();
        self.files().iter().any(|f| name(f) == name(file) && f.fold_key() != file.fold_key())
    }
}

/// The path of a link-like value: `a.pdf#page=2` for `[[a.pdf#page=2|A]]`, and for the same without its
/// brackets.
pub fn unlink(v: &str) -> &str {
    let v = v.strip_prefix("[[").unwrap_or(v);
    let v = v.strip_suffix("]]").unwrap_or(v);
    trim(v.split('|').next().unwrap_or_default())
}

/// The values of a property, one or a list, without the blank ones.
pub(crate) fn filled(v: &PropertyValue) -> Vec<String> {
    let mut all = match v {
        PropertyValue::List(items) => items.clone(),
        one => vec![as_text(one)],
    };
    all.retain(|s| !s.chars().all(is_space));
    all
}

impl Library {
    /// The file a link-like value reaches from a note.
    pub fn resolve_link(&self, value: &str, from: &VaultPath) -> Option<VaultPath> {
        let path = trim(unlink(value).split('#').next().unwrap_or_default());
        if path.is_empty() { None } else { self.links().resolve(path, from) }
    }

    /// A note's attachments as written. The property earlier versions kept the PDF in comes first: it was
    /// the note's PDF, so it still is.
    pub fn attachment_values(&self, properties: &Properties) -> Vec<String> {
        let settings = self.settings();
        let mut list = filled(properties.get(settings.prop(PropertyKey::Attachments)));
        if let Some(legacy) = filled(properties.get(&settings.legacy_pdf_property)).into_iter().next() {
            list.retain(|v| unlink(v) != unlink(&legacy));
            list.insert(0, legacy);
        }
        list
    }

    /// The files a note's attachments lead to, in order, each once. A broken link is left out.
    pub fn attachment_files(&self, note: &VaultPath) -> Vec<VaultPath> {
        let mut out = Vec::new();
        for value in self.attachment_values(&self.properties(note)) {
            if let Some(file) = self.resolve_link(&value, note).filter(|f| !out.contains(f)) {
                out.push(file);
            }
        }
        out
    }

    /// The note's main file: its attachment in the most preferred format.
    pub fn main_attachment(&self, note: &VaultPath) -> Option<VaultPath> {
        pick_main(&self.attachment_files(note), VaultPath::extension, &self.settings().preferred_formats).cloned()
    }

    /// The first attached PDF, for what reads PDFs.
    pub fn pdf_of(&self, note: &VaultPath) -> Option<VaultPath> {
        self.attachment_files(note).into_iter().find(|f| f.extension() == "pdf")
    }

    /// The shortest path that leads from a note to a file and to no other: its name, or its whole path. A
    /// note goes without its `.md`, unless `extension` asks for it.
    pub fn link_path(&self, target: &VaultPath, from: &VaultPath, extension: bool) -> String {
        let written = |s: &str| match s.char_indices().rev().nth(2) {
            Some((dot, '.')) if target.is_note() && !extension => s[..dot].to_string(),
            _ => s.to_string(),
        };
        let short = written(target.name());
        // An index late by one write does not know the file yet: its name alone will do.
        let reaches = self.links().resolve(&short, from).is_none_or(|found| found.fold_key() == target.fold_key());
        if reaches && !self.links().shares_name(target) { short } else { written(target.as_str()) }
    }

    /// A link for a property of `note`: `[[smith2020.pdf]]`.
    pub fn link_to(&self, target: &VaultPath, note: &VaultPath) -> String {
        format!("[[{}]]", self.link_path(target, note, true))
    }
}
