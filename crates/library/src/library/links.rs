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

pub trait LinkResolver: Send + Sync {
    fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath>;
    fn shares_name(&self, file: &VaultPath) -> bool;
    fn names_of(&self, _note: &VaultPath) -> Option<Vec<String>> {
        None
    }
}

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

pub fn unlink(v: &str) -> &str {
    let v = v.strip_prefix("[[").unwrap_or(v);
    let v = v.strip_suffix("]]").unwrap_or(v);
    trim(v.split('|').next().unwrap_or_default())
}

pub(crate) fn filled(v: &PropertyValue) -> Vec<String> {
    let mut all = match v {
        PropertyValue::List(items) => items.clone(),
        one => vec![as_text(one)],
    };
    all.retain(|s| !s.chars().all(is_space));
    all
}

impl Library {
    pub fn resolve_link(&self, value: &str, from: &VaultPath) -> Option<VaultPath> {
        let path = trim(unlink(value).split('#').next().unwrap_or_default());
        if path.is_empty() { None } else { self.links().resolve(path, from) }
    }

    pub fn attachment_values(&self, properties: &Properties) -> Vec<String> {
        let settings = self.settings();
        let mut list = filled(properties.get(settings.prop(PropertyKey::Attachments)));
        if let Some(legacy) = filled(properties.get(&settings.legacy_pdf_property)).into_iter().next() {
            list.retain(|v| unlink(v) != unlink(&legacy));
            list.insert(0, legacy);
        }
        list
    }

    pub fn attachment_files(&self, note: &VaultPath) -> Vec<VaultPath> {
        self.attached(&self.properties(note), note)
    }

    fn attached(&self, properties: &Properties, note: &VaultPath) -> Vec<VaultPath> {
        let mut out = Vec::new();
        for value in self.attachment_values(properties) {
            if let Some(file) = self.resolve_link(&value, note).filter(|f| !out.contains(f)) {
                out.push(file);
            }
        }
        out
    }

    pub fn main_attachment(&self, note: &VaultPath) -> Option<VaultPath> {
        pick_main(&self.attachment_files(note), VaultPath::extension, &self.settings().preferred_formats).cloned()
    }

    pub fn pdf_of(&self, note: &VaultPath) -> Option<VaultPath> {
        self.pdf_among(&self.properties(note), note)
    }

    pub fn pdf_among(&self, properties: &Properties, note: &VaultPath) -> Option<VaultPath> {
        self.attached(properties, note).into_iter().find(|f| f.extension() == "pdf")
    }

    pub fn link_path(&self, target: &VaultPath, from: &VaultPath, extension: bool) -> String {
        let written = |s: &str| match s.char_indices().rev().nth(2) {
            Some((dot, '.')) if target.is_note() && !extension => s[..dot].to_string(),
            _ => s.to_string(),
        };
        let short = written(target.name());
        let reaches = self.links().resolve(&short, from).is_none_or(|found| found.fold_key() == target.fold_key());
        if reaches && !self.links().shares_name(target) { short } else { written(target.as_str()) }
    }

    pub fn link_to(&self, target: &VaultPath, note: &VaultPath) -> String {
        format!("[[{}]]", self.link_path(target, note, true))
    }
}
