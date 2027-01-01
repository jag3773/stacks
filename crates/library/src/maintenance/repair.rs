use logic::{lang::tr, path::VaultPath};

use crate::{
    health::AttachmentRepair,
    library::{Exclusive, Properties, filled, unlink},
    properties::PropertyKey::Attachments,
    traits::LibraryError,
};

pub fn apply_repair(library: &Exclusive, r: &AttachmentRepair) -> Result<bool, LibraryError> {
    let exists = |file: &VaultPath| library.vault().exists(file);
    if !exists(&r.note) || r.file.as_ref().is_some_and(|file| !exists(file)) {
        return Ok(false);
    }
    let mut applied = false;
    library.edit_properties(&r.note, |p| {
        applied = repair(library, r, p);
        Ok(())
    })?;
    Ok(applied)
}

fn repair(library: &Exclusive, r: &AttachmentRepair, p: &mut Properties) -> bool {
    let settings = library.settings();
    let (legacy_key, key) = (&settings.legacy_pdf_property, settings.prop(Attachments));
    if r.legacy.is_some() && filled(p.get(legacy_key)).into_iter().next() != r.legacy {
        return false;
    }
    let mut list = filled(p.get(key));
    let leads_to = |v: &String| library.resolve_link(v, &r.note);
    if let Some(file) = r.file.as_ref().filter(|_| r.previous.is_none()) {
        let now = filled(p.get(legacy_key));
        let mut now = now.iter().chain(&list).filter_map(leads_to);
        if now.any(|f| f != *file && f.extension() == file.extension()) {
            return false;
        }
    }
    if r.legacy.is_some() {
        let mut legacy = filled(p.get(legacy_key));
        list.retain(|v| !legacy.iter().any(|l| unlink(l) == unlink(v)));
        legacy.append(&mut list);
        list = legacy;
    }
    let link = r.file.as_ref().map(|file| library.link_to(file, &r.note));
    if let Some(previous) = &r.previous {
        let broken = |v: &&mut String| unlink(v) == unlink(previous);
        let mut found = list.iter_mut().filter(broken).peekable();
        if found.peek().is_none() {
            return false;
        }
        if let Some(link) = &link {
            found.for_each(|v| v.clone_from(link));
        }
    } else if let Some(link) = link.filter(|_| !list.iter().any(|v| leads_to(v) == r.file)) {
        list.insert(0, link);
    }
    let mut once: Vec<String> = Vec::new();
    for v in list {
        if !once.iter().any(|o| unlink(o) == unlink(&v)) {
            once.push(v);
        }
    }
    p.set(key, once.into());
    if r.legacy.is_some() {
        p.remove(legacy_key);
    }
    true
}

pub fn describe_repair(r: &AttachmentRepair, attachments: &str, legacy_pdf: &str) -> String {
    let mut parts = Vec::new();
    let same = r.legacy == r.previous;
    if let Some(legacy) = r.legacy.as_ref().filter(|_| !same) {
        parts.push(format!("{legacy_pdf} {legacy}  →  {attachments}"));
    }
    if let Some(file) = &r.file {
        let from = match &r.previous {
            Some(previous) => format!("{previous} ({})", tr("not found", "introuvable")),
            None => tr("(nothing)", "(rien)").to_string(),
        };
        let property = if same && r.legacy.is_some() { format!("{legacy_pdf} ") } else { String::new() };
        parts.push(format!("{property}{from}  →  {file}"));
    }
    parts.join("; ")
}
