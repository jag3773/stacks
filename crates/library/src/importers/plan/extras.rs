use logic::{front::PropertyValue, lang::tr, path::VaultPath};

use super::{
    ImportOptions,
    note::{Properties, VaultNote},
    report::{ImportReport, MissingAttachment, StatusConflict},
    tags::{TagRule, rule_of, tag_text},
};
use crate::{
    attachments::by_preference,
    importers::{
        Record,
        record::{fill, unique},
    },
    js::{re, trim},
    properties::PropertyKey,
    settings::CollectionRule,
    text::as_text,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    pub citekey: String,
    pub status: Option<String>,
    pub collections: Vec<String>,
    pub tags: Vec<String>,
    pub tag_properties: Properties,
    pub attachments: Vec<VaultPath>,
    pub added: Option<String>,
    pub zotero: Option<String>,
    pub notes: Vec<String>,
}

pub(super) fn extras_of(
    r: &Record,
    citekey: String,
    note: Option<&VaultNote>,
    rules: &[TagRule],
    o: &ImportOptions,
    report: &mut ImportReport,
) -> Extras {
    let status_property = o.settings.prop(PropertyKey::Status);
    let (mut tag_properties, mut tags) = (Properties::new(), Vec::new());
    let mut tag_status: Option<(usize, String)> = None;
    for tag in r.tags.iter().filter(|tag| o.choices.automatic_tags || !tag.automatic) {
        match rule_of(rules, &tag.tag) {
            Some((place, rule)) if rule.property == status_property => {
                if tag_status.as_ref().is_none_or(|(first, _)| place < *first) {
                    tag_status = Some((place, as_text(&rule.value)));
                }
            }
            Some((_, rule)) => set(&mut tag_properties, &rule.property, &rule.value),
            None => tags.push(tag_text(&tag.tag)),
        }
    }
    let (mut collections, mut statuses) = (Vec::new(), Vec::new());
    for name in &r.collections {
        match o.choices.collections.get(name) {
            Some(CollectionRule::Status { status }) => statuses.extend(Some(status.as_str()).filter(|s| !s.is_empty())),
            Some(CollectionRule::Drop) => {}
            Some(CollectionRule::Collection) | None => collections.push(name.clone()),
        }
    }
    let status = tag_status
        .map(|(_, status)| status)
        .filter(|status| !status.is_empty())
        .or_else(|| annotated_status(&statuses, note, o, report))
        .or_else(|| furthest(&statuses, o).map(String::from))
        .or_else(|| Some(o.choices.fallback_status.clone()).filter(|status| !status.is_empty()));
    let library = r.zotero_library.as_deref().unwrap_or("library");
    Extras {
        status,
        collections: unique(collections),
        tags: unique(tags.into_iter().filter(|tag| !tag.is_empty())),
        tag_properties,
        attachments: attachments(r, &citekey, o, report),
        added: r.added.clone(),
        zotero: r.zotero_key.as_ref().map(|key| format!("zotero://select/{library}/items/{key}")),
        notes: r.notes.iter().filter(|note| !trim(note).is_empty()).cloned().collect(),
        citekey,
    }
}

fn set(properties: &mut Properties, key: &str, value: &PropertyValue) {
    match properties.iter_mut().find(|(k, _)| k == key) {
        Some((_, old)) => *old = value.clone(),
        None => properties.push((key.to_string(), value.clone())),
    }
}

fn furthest<'a>(statuses: &[&'a str], o: &ImportOptions) -> Option<&'a str> {
    let place = |status: &str| o.settings.statuses.iter().position(|s| s == status);
    let rank = |status: &str| place(status).filter(|_| status != o.choices.fallback_status);
    statuses.iter().rev().max_by_key(|status| rank(status)).copied()
}

fn annotated_status(
    statuses: &[&str],
    note: Option<&VaultNote>,
    o: &ImportOptions,
    report: &mut ImportReport,
) -> Option<String> {
    let annotated = Some(&o.choices.annotated_status).filter(|status| !status.is_empty())?;
    let note = note.filter(|note| note.annotated)?;
    if let Some(status) = furthest(statuses, o).filter(|status| status != annotated) {
        let detail = tr(
            "{} by collection, but already annotated; set {}",
            "{} par sa collection, mais déjà annotée ; mise à {}",
        );
        let detail = fill(detail, &[status, annotated]);
        report.status_conflicts.push(StatusConflict { note: note.path.clone(), detail });
    }
    Some(annotated.clone())
}

fn attachments(r: &Record, citekey: &str, o: &ImportOptions, report: &mut ImportReport) -> Vec<VaultPath> {
    let mut found = Vec::new();
    for path in r.attachments.iter().filter(|path| !trim(path).is_empty()) {
        if let Some(file) = (o.find_attachment)(path) {
            found.push(file.as_str().to_string());
        } else if re!(r"(?i)[\\/]storage[\\/][A-Z0-9]{8}[\\/][^\\/]+\.html?$").is_match(path) {
            report.snapshots_left_in_zotero += 1;
        } else {
            let missing = MissingAttachment { citekey: citekey.to_string(), path: path.clone() };
            report.attachments_not_in_vault.push(missing);
        }
    }
    let ordered = by_preference(&unique(found), &o.settings.preferred_formats);
    ordered.iter().filter_map(|path| VaultPath::new(path).ok()).collect()
}
