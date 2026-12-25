//! The report of an import, as Markdown: the counts, then each list that needs a look. In the plugin's
//! English, but for the reasons the plan gives, which are in the user's language.

use std::collections::HashSet;

use logic::path::VaultPath;

use super::Left;
use crate::{
    importers::{
        plan::{ImportPlan, ImportReport},
        undo::ImportBackup,
    },
    settings::ImportChoices,
};

/// What an import did, for its report.
pub struct Done<'a> {
    pub backup: &'a ImportBackup,
    pub left: &'a [Left],
    /// How many notes have the metadata of their record.
    pub updated: usize,
}

fn link(path: &VaultPath) -> String {
    format!("[[{}]]", path.as_str().strip_suffix(".md").unwrap_or(path.as_str()))
}

/// Lines of Markdown.
#[derive(Default)]
struct Page(Vec<String>);

impl Page {
    fn add(&mut self, lines: &[&str]) {
        self.0.extend(lines.iter().map(|line| line.to_string()));
    }

    fn row(&mut self, name: &str, count: usize) {
        self.0.push(format!("| {name} | {count} |"));
    }

    /// A list under a heading that counts it, in order. An empty one is left out.
    fn section(&mut self, heading: &str, items: impl IntoIterator<Item = String>, note: &str) {
        let mut items: Vec<String> = items.into_iter().map(|item| format!("- {item}")).collect();
        if items.is_empty() {
            return;
        }
        items.sort();
        self.add(&["", &format!("## {heading} ({})", items.len()), ""]);
        if !note.is_empty() {
            self.add(&[note, ""]);
        }
        self.0.append(&mut items);
    }
}

/// The report of an import, or its preview when nothing is done yet.
pub fn import_report_markdown(plan: &ImportPlan, choices: &ImportChoices, done: Option<&Done>) -> String {
    let (r, zotero) = (&plan.report, plan.source == "Zotero");
    let either = |a: &'static str, b: &'static str| if zotero { a } else { b };
    let renamed: HashSet<&str> =
        done.iter().flat_map(|done| &done.backup.renamed).map(|renamed| renamed.from.as_str()).collect();
    let mut page = Page::default();
    let written = if done.is_some() { "Written" } else { "Dry run: nothing written" };
    page.add(&[&format!("# {} import", plan.source), "", &format!("From `{}`. {written}.", choices.export_path), ""]);
    if let Some(stopped) = done.and_then(|done| done.backup.stopped) {
        let line = format!(
            "Stopped after {} of {} notes. Run the import again to finish: notes already written are matched and updated, not duplicated.",
            stopped.done, stopped.total
        );
        page.add(&[&line, ""]);
    }
    counts(&mut page, plan, done, either);
    if let Some(done) = done {
        let left = done.left.iter().map(|left| format!("{}: {}", link(&left.note), left.why));
        page.section("Notes left as they were", left, "Run the import again once this is put right.");
    }
    page.section(
        "Problems in the file",
        r.diagnostics.iter().map(|d| format!("{}: {}", d.record, d.problem)),
        "Records that couldn't be read are left out; fix them in the file and run the import again.",
    );
    page.section(
        either("Duplicates in Zotero, not created", "Possible duplicates, not created"),
        r.duplicate_records.iter().map(|d| {
            let advice = either(" Consider deleting it in Zotero.", "");
            format!("`{}` \"{}\" matches {}.{advice}", d.citekey, d.title, link(&d.note))
        }),
        either("", "A note with the same title exists. If it is the same work, give the note the record's citekey, DOI or ISBN and run the import again to update it."),
    );
    page.section("Items without a note, not created", r.not_created.iter().map(|key| format!("`{key}`")), "");
    page.section(
        "Duplicate notes to merge",
        r.duplicate_notes
            .iter()
            .map(|d| format!("{} is another note for `{}`, kept as {}", link(&d.note), d.citekey, link(&d.kept))),
        "Move any unique annotations into the kept note, point links at it, then delete the duplicate.",
    );
    page.section(
        either("Citekeys that changed in Better BibTeX", "Citekeys that differ from the file"),
        r.key_changes.iter().map(|k| {
            // Since the plan, the note may have changed or its new name been taken.
            let renamed = done.map_or(k.renamed, |_| renamed.contains(k.note.as_str()));
            let outcome = match k.reason {
                _ if renamed => " (renamed)".to_string(),
                Some(why) => format!(" (not renamed: {why})"),
                None => String::new(),
            };
            format!("{} → `{}`{outcome}", link(&k.note), k.citekey)
        }),
        "",
    );
    notes_and_files(&mut page, plan);
    unmapped(&mut page, r, zotero);
    if zotero {
        page.add(&["", "## Annotations", "", "Better BibTeX exports don't include annotations made in Zotero's PDF reader. Highlights already in your notes (for example from the Zotero Integration plugin) are untouched. To bring the rest across, in Zotero choose File → Export PDF… on each annotated PDF, which writes the annotations into the file, keep that PDF in your vault, and run **Stacks: Extract annotations** on its note."]);
    }
    if done.is_some() {
        page.add(&["", "## Undo", "", "Run **Stacks: Undo last import** to restore every changed note, rename notes back and move created notes to the trash."]);
    }
    page.0.join("\n") + "\n"
}

/// The table of counts: of what was done, or of what would be.
fn counts(
    page: &mut Page,
    plan: &ImportPlan,
    done: Option<&Done>,
    either: impl Fn(&'static str, &'static str) -> &'static str,
) {
    let r = &plan.report;
    let planned = r.key_changes.iter().filter(|k| k.renamed).count();
    let (updated, created, renamed) = match done {
        Some(done) => (done.updated, done.backup.created.len(), done.backup.renamed.len()),
        None => (plan.updates.len(), plan.creates.len(), planned),
    };
    page.add(&["| | Count |", "|---|---|"]);
    page.row(either("Items in the export", "Records in the file"), r.items);
    page.row("Notes updated", updated);
    for (by, count) in r.matched.iter().filter(|(_, count)| **count > 0) {
        page.row(&format!("· matched by {}", by.written()), *count);
    }
    page.row("Notes created", created);
    page.row("Notes renamed to current citekeys", renamed);
    page.row("Frontmatter repaired", r.repaired_notes.len());
    if plan.source == "Zotero" {
        page.row("Web snapshots left in Zotero's storage", r.snapshots_left_in_zotero);
    }
    let not_copied =
        either("Zotero child notes not copied into existing notes", "Record notes not copied into existing notes");
    page.row(not_copied, r.notes_not_copied);
    if !r.diagnostics.is_empty() {
        page.row("Records with problems", r.diagnostics.len());
    }
}

fn notes_and_files(page: &mut Page, plan: &ImportPlan) {
    let r = &plan.report;
    page.section(
        "Notes from a group library",
        r.group_notes.iter().map(link),
        "A personal export doesn't include group libraries. These notes keep their own properties.",
    );
    page.section(
        "Notes whose Zotero item isn't in the export",
        r.missing_from_export.iter().map(link),
        "Probably deleted from Zotero after the note was made.",
    );
    page.section("Repaired frontmatter", r.repaired_notes.iter().map(link), "");
    let lost = plan.updates.iter().filter_map(|u| Some((link(&u.note), &u.repaired.as_ref()?.lost)));
    page.section(
        "Lines lost in repaired frontmatter",
        lost.flat_map(|(note, lines)| lines.iter().map(move |line| format!("{note}: `{}`", line.trim()))),
        "These lines aren't valid YAML and couldn't be kept. The backup of the import has them; copy back what you need.",
    );
    page.section(
        "Status decided against a collection",
        r.status_conflicts.iter().map(|c| format!("{}: {}", link(&c.note), c.detail)),
        "",
    );
    page.section(
        "Attachments outside the vault",
        r.attachments_not_in_vault.iter().map(|a| format!("`{}`: {}", a.citekey, a.path)),
        "Stacks never copies files from outside the vault. Move them into the vault (for example, your attachments folder) and run the import again to link them.",
    );
}

/// The fields the import does not read. For a file, with the first records that have each.
fn unmapped(page: &mut Page, r: &ImportReport, zotero: bool) {
    let line = |(field, records): (&String, &Vec<String>)| {
        let count = records.len();
        if zotero {
            return format!("`{field}`: {count} items");
        }
        let first: Vec<String> = records.iter().take(5).map(|key| format!("`{key}`")).collect();
        let (noun, more) = (if count == 1 { "record" } else { "records" }, if count > 5 { ", …" } else { "" });
        format!("`{field}`: {count} {noun} ({}{more})", first.join(", "))
    };
    page.section(
        if zotero { "Zotero fields not imported" } else { "Fields not imported" },
        r.unmapped.iter().map(line),
        "These fields aren't part of the citation record (see docs/citation-fields.md).",
    );
}
