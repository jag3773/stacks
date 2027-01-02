mod attachments;
mod fields;
mod report;

use std::collections::BTreeMap;

use logic::{dates::day_number, front::PropertyValue, path::VaultPath};

pub use report::{Commands, ReportContext, health_report_markdown, path_link};

use crate::{
    duplicates::{DuplicateGroup, first},
    js::{re, trim},
    library::Properties,
    properties::{PropertyKey, PropertyNames},
    traits::Date,
};

const DAY_MS: u64 = 86_400_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealthAttachment {
    pub value: String,
    pub resolves_to: Option<VaultPath>,
}

#[derive(Clone, Debug)]
pub struct HealthNote {
    pub path: VaultPath,
    pub properties: Result<Properties, String>,
    pub expected_name: Option<String>,
    pub attachments: Vec<HealthAttachment>,
    pub legacy_pdf: Option<String>,
    pub attachment_names: Vec<String>,
    pub linked: Vec<VaultPath>,
    pub modified_ms: u64,
}

#[derive(Clone, Debug)]
pub struct HealthFile {
    pub path: VaultPath,
    pub in_attachments: bool,
}

pub struct HealthInput {
    pub notes: Vec<HealthNote>,
    pub files: Vec<HealthFile>,
    pub duplicates: Vec<DuplicateGroup>,
}

pub struct HealthOptions<'a> {
    pub names: &'a PropertyNames,
    pub stale_days: f64,
    pub stale_statuses: &'a [String],
    pub now_ms: u64,
    pub today: Date,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentRepair {
    pub note: VaultPath,
    pub file: Option<VaultPath>,
    pub previous: Option<String>,
    pub legacy: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedCitekey {
    pub citekey: String,
    pub paths: Vec<VaultPath>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misnamed {
    pub path: VaultPath,
    pub citekey: String,
    pub expected: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenAttachment {
    pub path: VaultPath,
    pub value: String,
    pub candidate: Option<VaultPath>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orphan {
    pub path: VaultPath,
    pub candidate_note: Option<VaultPath>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stale {
    pub path: VaultPath,
    pub status: String,
    pub days: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingFields {
    pub path: VaultPath,
    pub kind: String,
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HealthReport {
    pub checked: usize,
    pub broken_properties: Vec<(VaultPath, String)>,
    pub missing_citekey: Vec<VaultPath>,
    pub duplicate_citekeys: Vec<SharedCitekey>,
    pub filename_mismatch: Vec<Misnamed>,
    pub unresolved_attachments: Vec<BrokenAttachment>,
    pub orphan_attachments: Vec<Orphan>,
    pub legacy_pdf: Vec<(VaultPath, String)>,
    pub stale: Vec<Stale>,
    pub missing_type: Vec<VaultPath>,
    pub unknown_type: Vec<(VaultPath, String)>,
    pub missing_fields: Vec<MissingFields>,
    pub duplicates: Vec<DuplicateGroup>,
    pub repairs: Vec<AttachmentRepair>,
}

pub fn day_of_value(v: &PropertyValue) -> Option<i64> {
    let text = first(v);
    let found = re!(r"^(\d{4})-(\d{2})-(\d{2})").captures(&text)?;
    let number = |i: usize| found[i].parse::<u32>().ok();
    let (year, month, day) = (number(1)?, number(2)?, number(3)?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| day_number((year as i32, month, day)))
}

pub fn check_health(input: HealthInput, o: &HealthOptions) -> HealthReport {
    let HealthInput { mut notes, mut files, duplicates } = input;
    notes.sort_by(|a, b| a.path.cmp(&b.path));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut r = HealthReport { checked: notes.len(), duplicates, ..HealthReport::default() };
    let mut keys: BTreeMap<String, SharedCitekey> = BTreeMap::new();
    for n in &notes {
        let p = match &n.properties {
            Ok(p) => p,
            Err(why) => {
                r.broken_properties.push((n.path.clone(), why.clone()));
                continue;
            }
        };
        let citekey = first(p.get(o.names.get(PropertyKey::Citekey)));
        if citekey.is_empty() {
            r.missing_citekey.push(n.path.clone());
        } else {
            let shared = SharedCitekey { citekey: citekey.clone(), paths: Vec::new() };
            keys.entry(citekey.to_lowercase()).or_insert(shared).paths.push(n.path.clone());
            if let Some(expected) = n.expected_name.clone().filter(|name| name != n.path.stem()) {
                r.filename_mismatch.push(Misnamed { path: n.path.clone(), citekey, expected });
            }
        }
        r.stale.extend(stale(n, p, o));
        fields::check(n, p, o.names, &mut r);
    }
    attachments::check(&notes, &files, o.names.get(PropertyKey::Citekey), &mut r);
    r.duplicate_citekeys = keys.into_values().filter(|shared| shared.paths.len() > 1).collect();
    r.duplicate_citekeys.sort_by(|a, b| a.citekey.cmp(&b.citekey));
    r
}

fn stale(n: &HealthNote, p: &Properties, o: &HealthOptions) -> Option<Stale> {
    let status = first(p.get(o.names.get(PropertyKey::Status)));
    let mut watched = o.stale_statuses.iter().map(|s| trim(s)).filter(|s| !s.is_empty()).peekable();
    let is_watched = watched.peek().is_none() || watched.any(|s| s == status);
    if o.stale_days <= 0. || status.is_empty() || !is_watched {
        return None;
    }
    let Date { year, month, day } = o.today;
    let today = day_number((year, month.into(), day.into()));
    let added = day_of_value(p.get(o.names.get(PropertyKey::Added))).map(|day| today - day);
    let modified = (n.modified_ms > 0).then(|| (o.now_ms.saturating_sub(n.modified_ms) / DAY_MS) as i64);
    let days = added.into_iter().chain(modified).min()?;
    (days as f64 > o.stale_days).then(|| Stale { path: n.path.clone(), status, days })
}

pub fn problem_count(r: &HealthReport) -> usize {
    r.broken_properties.len()
        + r.missing_citekey.len()
        + r.duplicate_citekeys.len()
        + r.filename_mismatch.len()
        + r.unresolved_attachments.len()
        + r.orphan_attachments.len()
        + r.legacy_pdf.len()
        + r.stale.len()
        + r.missing_type.len()
        + r.unknown_type.len()
        + r.missing_fields.len()
        + r.duplicates.len()
}
