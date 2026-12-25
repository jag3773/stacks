//! The health check of the library: from what was read of the vault, its problems and the repairs that can
//! be offered. It writes nothing.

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

/// An attachment of a note as it is written, and the file it leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealthAttachment {
    pub value: String,
    pub resolves_to: Option<VaultPath>,
}

/// What was read of a reference note.
#[derive(Clone, Debug)]
pub struct HealthNote {
    pub path: VaultPath,
    /// The properties, or why they cannot be read.
    pub properties: Result<Properties, String>,
    /// The file name, without extension, its citekey gives it.
    pub expected_name: Option<String>,
    /// The value of the older PDF property is among them, first.
    pub attachments: Vec<HealthAttachment>,
    /// The value of the property earlier versions kept the PDF in.
    pub legacy_pdf: Option<String>,
    /// The names, without extension, of a file named after its citekey.
    pub attachment_names: Vec<String>,
    /// The files it links to, from its properties and its text.
    pub linked: Vec<VaultPath>,
    /// 0 when it is not known.
    pub modified_ms: u64,
}

/// A file of the vault that is not a note.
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
    /// A note unchanged for more days than this is reported; 0 for never.
    pub stale_days: f64,
    /// The statuses this is watched for; none for all of them.
    pub stale_statuses: &'a [String],
    pub now_ms: u64,
    pub today: Date,
}

/// A change to the attachments of one note, for `maintenance` to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentRepair {
    pub note: VaultPath,
    /// The file to link.
    pub file: Option<VaultPath>,
    /// The broken value it replaces.
    pub previous: Option<String>,
    /// The value of the older PDF property, to move into the attachments.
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
    /// The one file it could be.
    pub candidate: Option<VaultPath>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orphan {
    pub path: VaultPath,
    /// The one note it is named after.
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

/// The problems of a library, each in path order.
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
    /// What can be offered to the user, one after the other. Not a problem of its own.
    pub repairs: Vec<AttachmentRepair>,
}

/// The number of the day a property holds, with or without a time.
pub fn day_of_value(v: &PropertyValue) -> Option<i64> {
    let text = first(v);
    let found = re!(r"^(\d{4})-(\d{2})-(\d{2})").captures(&text)?;
    let number = |i: usize| found[i].parse::<u32>().ok();
    let (year, month, day) = (number(1)?, number(2)?, number(3)?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| day_number((year as i32, month, day)))
}

/// Runs every check. The same input gives the same report.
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

/// The note, if it kept its status for too long. No one records when a property changed: the last change of
/// the note, or the day it was added, is the latest its status can be from, so none is reported too early.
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

/// How many problems the report has; a group of duplicates is one.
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
