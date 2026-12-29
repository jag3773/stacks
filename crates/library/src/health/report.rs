//! The note the check writes its report in. The plugin writes the same one, so it stays in its English.

use logic::path::VaultPath;

use super::{HealthReport, problem_count};
use crate::{
    duplicates::{DuplicateGroup, describe_reason},
    js::number,
    properties::{PropertyKey, PropertyNames},
};

/// The names of the commands, as the user finds them.
#[derive(Clone, Copy, Debug)]
pub struct Commands<'a> {
    pub check: &'a str,
    pub relink: &'a str,
    pub review: &'a str,
    pub merge_current: &'a str,
}

pub struct ReportContext<'a> {
    /// When the check ran, as it is shown.
    pub date: &'a str,
    pub stale_days: f64,
    pub commands: Commands<'a>,
    pub names: &'a PropertyNames,
    /// The property earlier versions kept the PDF in.
    pub legacy_pdf_property: &'a str,
}

/// A link that leads to this file even when another has its name.
pub fn path_link(path: &VaultPath) -> String {
    let bare = |s: &str| s.strip_suffix(".md").unwrap_or(s).to_string();
    let (target, shown) = (bare(path.as_str()), bare(path.name()));
    if target == shown { format!("[[{target}]]") } else { format!("[[{target}|{shown}]]") }
}

fn code(s: &str) -> String {
    format!("`{}`", s.replace('`', "'"))
}

/// A part of the report. One without items is left out, but not from the table at the top.
struct Section {
    heading: String,
    items: Vec<String>,
    note: String,
}

fn section(heading: impl Into<String>, items: Vec<String>, note: impl Into<String>) -> Section {
    Section { heading: heading.into(), items, note: note.into() }
}

/// The report: a table of the checks, then the problems of each and what to do about them.
pub fn health_report_markdown(r: &HealthReport, c: &ReportContext) -> String {
    let mut lines = vec![
        "# Library health check".to_string(),
        String::new(),
        format!(
            "Checked {} reference notes on {}. The check only reads your notes; this report is rewritten each time \
             **{}** runs, so edits here are lost. Repairs are separate commands that show a preview first.",
            r.checked, c.date, c.commands.check
        ),
        String::new(),
        "| Check | Problems |".to_string(),
        "|---|---|".to_string(),
    ];
    let sections = [notes(r), files(r, c), content(r, c)].into_iter().flatten().collect::<Vec<_>>();
    lines.extend(sections.iter().map(|s| format!("| {} | {} |", s.heading, s.items.len())));
    if problem_count(r) == 0 {
        lines.extend([String::new(), "Nothing to fix.".to_string()]);
    }
    for s in sections.into_iter().filter(|s| !s.items.is_empty()) {
        lines.extend([String::new(), format!("## {} ({})", s.heading, s.items.len()), String::new()]);
        if !s.note.is_empty() {
            lines.extend([s.note, String::new()]);
        }
        lines.extend(s.items.iter().map(|item| format!("- {item}")));
    }
    lines.join("\n") + "\n"
}

/// What is wrong with the notes as such.
fn notes(r: &HealthReport) -> Vec<Section> {
    let links = |paths: &[VaultPath]| paths.iter().map(path_link).collect::<Vec<_>>();
    let broken = r
        .broken_properties
        .iter()
        .map(|(path, why)| format!("{}: {}", path_link(path), why.split('\n').next().unwrap_or_default()));
    let shared = r.duplicate_citekeys.iter().map(|d| format!("{}: {}", code(&d.citekey), links(&d.paths).join(", ")));
    let misnamed = r.filename_mismatch.iter().map(|m| {
        format!("{}: citekey {}, expected filename {}", path_link(&m.path), code(&m.citekey), code(&m.expected))
    });
    vec![
        section(
            "Frontmatter that doesn't parse",
            broken.collect(),
            "Obsidian shows these notes without properties, so Stacks can't read them. Open each one in source mode and fix the YAML.",
        ),
        section("No citekey", links(&r.missing_citekey), "Run **Complete current reference** on each to give it one."),
        section(
            "Citekeys used by more than one note",
            shared.collect(),
            "Citations can only point at one of them. Merge them if they are the same work, or run **Regenerate citekey for current note** on one.",
        ),
        section(
            "Filename doesn't match the citekey",
            misnamed.collect(),
            "Rename the note (links update), or correct the citekey property.",
        ),
    ]
}

/// What is wrong with the attachments.
fn files(r: &HealthReport, c: &ReportContext) -> Vec<Section> {
    let (attachments, legacy, relink) =
        (c.names.get(PropertyKey::Attachments), c.legacy_pdf_property, c.commands.relink);
    let unresolved = r.unresolved_attachments.iter().map(|u| {
        let found = u.candidate.as_ref().map(|f| format!(". Found {}", path_link(f))).unwrap_or_default();
        format!("{}: {}{found}", path_link(&u.path), code(&u.value))
    });
    let orphans = r.orphan_attachments.iter().map(|o| {
        let named = o.candidate_note.as_ref().map(|n| format!(", named like {}", path_link(n))).unwrap_or_default();
        format!("{}{named}", path_link(&o.path))
    });
    let old = r.legacy_pdf.iter().map(|(path, value)| format!("{}: {}", path_link(path), code(value)));
    let mut point = String::new();
    if r.unresolved_attachments.iter().any(|u| u.candidate.is_some()) {
        point = format!(
            "Run **{relink}** to point these at the file of the same format named after the citekey. You see each change before it is made."
        );
    }
    let mut unlinked = "No reference note links to these.".to_string();
    if r.orphan_attachments.iter().any(|o| o.candidate_note.is_some()) {
        unlinked += &format!(" **{relink}** can link the ones named after a note's citekey.");
    }
    vec![
        section(format!("Links in {attachments} that don't resolve"), unresolved.collect(), point),
        section("Files in the attachments folder with no note", orphans.collect(), unlinked),
        section(
            format!("Notes with the old {legacy} property"),
            old.collect(),
            format!(
                "Stacks now keeps every file in {attachments} and still reads {legacy} until it is moved. Run **{relink}** to move each into {attachments} and remove {legacy}."
            ),
        ),
    ]
}

/// What is wrong with what the notes say of their sources.
fn content(r: &HealthReport, c: &ReportContext) -> Vec<Section> {
    let stale =
        r.stale.iter().map(|s| format!("{}: {} for at least {} days", path_link(&s.path), code(&s.status), s.days));
    let unknown = r
        .unknown_type
        .iter()
        .map(|(path, kind)| format!("{}: {} isn't a known type, exported as a document", path_link(path), code(kind)));
    let mut kinds: Vec<String> = r.missing_type.iter().map(path_link).chain(unknown).collect();
    kinds.sort();
    let missing =
        r.missing_fields.iter().map(|m| format!("{} ({}): {}", path_link(&m.path), m.kind, m.fields.join(", ")));
    vec![
        section(
            "Possible duplicates",
            r.duplicates.iter().map(group).collect(),
            format!(
                "Exact matches only. Run **{}**, or open one of the notes and run **{}**. Nothing is merged without a preview.",
                c.commands.review, c.commands.merge_current
            ),
        ),
        section(
            format!("In one status for more than {} days", number(c.stale_days)),
            stale.collect(),
            "Counted from the note's last change (or its date added, if later), since Obsidian doesn't record when a status was set.",
        ),
        section(format!("No {}", c.names.get(PropertyKey::Type)), kinds, "See docs/citation-fields.md for the types."),
        section(
            "Missing citation fields",
            missing.collect(),
            "What a citation of this type needs. See docs/citation-fields.md.",
        ),
    ]
}

fn group(g: &DuplicateGroup) -> String {
    let pairs = g.pairs.iter().map(|pair| {
        let reasons: Vec<String> = pair.reasons.iter().map(describe_reason).collect();
        format!("{} and {}: {}", path_link(&pair.a), path_link(&pair.b), reasons.join("; "))
    });
    pairs.collect::<Vec<_>>().join("; ")
}
