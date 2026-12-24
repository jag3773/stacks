//! The upkeep of a vault's library: the health check and its report, the notes filed twice, and the repair
//! of attachments. The check only reads; each repair is a call of its own, made once the user saw it.
//! Merging duplicates is in `merge`.

mod repair;

use std::collections::BTreeSet;

use logic::{
    front::{self, PropertyValue},
    path::VaultPath,
};

pub use repair::{apply_repair, describe_repair};

use crate::{
    duplicates::{DupNote, DupOptions, DuplicateGroup, find_duplicates},
    health::{
        Commands, HealthAttachment, HealthFile, HealthInput, HealthNote, HealthOptions, HealthReport, ReportContext,
        check_health, health_report_markdown,
    },
    js::trim,
    library::{Library, Properties, folder_of},
    links::find_links,
    properties::PropertyKey::Citekey,
    template::safe_filename,
    text::as_text,
    traits::LibraryError,
};

/// The name of the report's note. It goes beside the references folder.
pub const REPORT_NAME: &str = "Stacks health check";
/// The property that says a note is the check's own report, which it may write again.
const REPORT_MARKER: (&str, &str) = ("stacks", "health-check");

/// The values of a property, one or a list, without the blank ones.
pub(crate) fn filled(v: &PropertyValue) -> Vec<String> {
    v.items().into_iter().filter(|s| !trim(s).is_empty()).collect()
}

/// The groups of reference notes that are of the same source.
pub fn duplicate_groups(library: &Library) -> Result<Vec<DuplicateGroup>, LibraryError> {
    let notes = library.reference_files()?.into_iter();
    let notes: Vec<DupNote> = notes.map(|path| DupNote { properties: library.properties(&path), path }).collect();
    Ok(duplicates_of(library, &notes))
}

fn duplicates_of(library: &Library, notes: &[DupNote]) -> Vec<DuplicateGroup> {
    let settings = library.settings();
    find_duplicates(notes, &DupOptions { names: &settings.property_names, url_properties: &settings.url_properties })
}

/// Runs every check. It only reads, and the files rather than the index, which may be late.
pub fn check(library: &Library) -> Result<HealthReport, LibraryError> {
    let settings = library.settings();
    let mut notes = Vec::new();
    for path in library.reference_files()? {
        match library.vault().read(&path) {
            // Deleted since it was listed.
            Err(LibraryError::NotFound(_)) => {}
            text => notes.push(read_note(library, path, text)),
        }
    }
    let mut files = library.vault().list(&VaultPath::root())?;
    // These are never the attachment of a source.
    files.retain(|f| !matches!(f.extension().as_str(), "md" | "canvas" | "base"));
    let files = files
        .into_iter()
        .map(|path| HealthFile { in_attachments: library.in_folder(&path, &settings.attachments_folder), path });
    let readable = notes.iter().filter_map(|n| {
        let properties = n.properties.as_ref().ok()?.clone();
        Some(DupNote { path: n.path.clone(), properties })
    });
    let duplicates = duplicates_of(library, &readable.collect::<Vec<_>>());
    let input = HealthInput { files: files.collect(), duplicates, notes };
    let options = HealthOptions {
        names: &settings.property_names,
        stale_days: settings.health_stale_days,
        stale_statuses: &settings.health_stale_statuses,
        now_ms: library.clock().now_ms(),
        today: library.clock().today(),
    };
    Ok(check_health(input, &options))
}

/// What the check needs of a note, from its text or from why it has none.
fn read_note(library: &Library, path: VaultPath, text: Result<String, LibraryError>) -> HealthNote {
    let settings = library.settings();
    let properties = text.as_ref().map_err(ToString::to_string).and_then(|text| match front::read_problem(text) {
        Some(why) => Err(why),
        None => Ok(Properties::from(front::properties(text))),
    });
    let links = text.as_ref().map(|text| find_links(text)).unwrap_or_default();
    let targets = links.iter().filter(|l| !l.target.is_empty());
    let mut linked: BTreeSet<VaultPath> = targets.filter_map(|l| library.links().resolve(&l.target, &path)).collect();
    let modified_ms = library.vault().modified_ms(&path).unwrap_or(0);
    let (mut attachments, mut legacy_pdf, mut expected_name, mut attachment_names) = (Vec::new(), None, None, vec![]);
    if let Ok(p) = &properties {
        for value in library.attachment_values(p) {
            let resolves_to = library.resolve_link(&value, &path);
            // A path without brackets is a link too, in a property.
            linked.extend(resolves_to.clone());
            attachments.push(HealthAttachment { value, resolves_to });
        }
        legacy_pdf = filled(p.get(&settings.legacy_pdf_property)).into_iter().next();
        let citekey = as_text(p.get(settings.prop(Citekey)));
        let citekey = trim(&citekey);
        if !citekey.is_empty() {
            let inputs = library.key_inputs(&path);
            expected_name = Some(library.format_name(&settings.filename_format, citekey, &inputs));
            attachment_names.push(safe_filename(citekey));
            attachment_names.push(library.format_name(&settings.attachment_filename_format, citekey, &inputs));
            attachment_names.dedup();
        }
    }
    let linked = linked.into_iter().collect();
    HealthNote { path, properties, expected_name, attachments, legacy_pdf, attachment_names, linked, modified_ms }
}

/// Writes the report, over the last one if there is one: the only file the check writes. A note of the user
/// at its place is left alone, and the report takes the next free name.
pub fn write_report(library: &Library, report: &HealthReport, commands: Commands) -> Result<VaultPath, LibraryError> {
    let settings = library.settings();
    let (key, value) = REPORT_MARKER;
    let context = ReportContext {
        date: &library.clock().today().to_string(),
        stale_days: settings.health_stale_days,
        commands,
        names: &settings.property_names,
        legacy_pdf_property: &settings.legacy_pdf_property,
    };
    let text = format!("---\n{key}: {value}\n---\n{}", health_report_markdown(report, &context));
    let folder = folder_of(&settings.references_folder)?.parent();
    let is_ours = |now: &str| front::get_property(now, key) == Some(PropertyValue::from(value));
    let mut n = 0;
    loop {
        let number = if n == 0 { String::new() } else { format!(" {n}") };
        let path = folder.join(&format!("{REPORT_NAME}{number}.md"))?;
        n += 1;
        library.assert_active()?;
        if !library.vault().exists(&path) {
            match library.vault().create(&path, text.as_bytes()) {
                // Another program just took the name.
                Err(LibraryError::NameTaken(_)) if library.vault().exists(&path) => continue,
                done => return done.map(|()| path),
            }
        }
        // Asked of the very text that is replaced: it may have become the user's since the last run.
        let mut ours = false;
        let written = library.edit_text(&path, |now| {
            ours = is_ours(now);
            Ok(if ours { text.clone() } else { now.to_string() })
        });
        match written {
            Ok(_) if ours => return Ok(path),
            // What cannot be read cannot be known to be the report.
            Ok(_) => {}
            Err(_) if !ours => {}
            Err(e) => return Err(e),
        }
    }
}
