//! The annotations of a source's PDF, written in the section of its note that is theirs. The rest of the
//! note is the user's: only that section and three properties change, in one write.

use logic::{
    front::PropertyValue,
    lang::{plural, tr},
    path::VaultPath,
};

use crate::{
    annotations::{
        RenderOptions, apply_annotation_block, collect_annotations, current_annotation_block, heading_level,
        parse_color_map, render_annotations,
    },
    js::trim,
    library::{Library, Properties},
    pdf::PdfReader,
    properties::PropertyKey::{Attachments, Highlights, LastHighlighted, Status},
    settings::Settings,
    text::as_text,
    traits::LibraryError,
};

/// What an extraction found and did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractSummary {
    pub note: VaultPath,
    pub pdf: VaultPath,
    pub count: usize,
    /// False when the note already showed these very annotations.
    pub changed: bool,
    /// Drawings, shapes, and the replies to them.
    pub skipped: usize,
    pub pages_without_text: Vec<usize>,
}

/// The reference notes this PDF is attached to, those it is the PDF of first.
pub fn notes_for(library: &Library, pdf: &VaultPath) -> Result<Vec<VaultPath>, LibraryError> {
    let mut notes = library.reference_files()?;
    notes.retain(|note| library.attachment_files(note).contains(pdf));
    notes.sort_by_key(|note| library.pdf_of(note).as_ref() != Some(pdf));
    Ok(notes)
}

/// Reads the annotations of a note's PDF and writes them in the note, with their count, the day when they
/// changed, and the status the settings ask for. `bytes` stands for the content of the PDF, for a copy just
/// brought back. Slow, as `PdfReader` is; it needs no turn of the library, for it chooses no name.
pub fn extract(
    library: &Library,
    reader: &dyn PdfReader,
    note: &VaultPath,
    bytes: Option<&[u8]>,
) -> Result<ExtractSummary, LibraryError> {
    let settings = library.settings();
    let Some(pdf) = library.pdf_of(note) else {
        let why = tr("{} has no PDF in its {p} property.", "{} n'a pas de PDF dans sa propriété {p}.");
        let why = why.replace("{p}", settings.prop(Attachments)).replace("{}", note.stem());
        return Err(LibraryError::Invalid(why));
    };
    let read = match bytes {
        Some(bytes) => reader.annotations(bytes),
        None => reader.annotations(&library.vault().read_bytes(&pdf)?),
    };
    let found = collect_annotations(&read.map_err(|e| e.into_library_error(pdf.name()))?);
    let block = render_annotations(
        &found.annotations,
        &RenderOptions {
            linktext: &library.link_path(&pdf, note, true),
            colors: &parse_color_map(&settings.color_map).0,
            page_heading_level: heading_level(&settings.annotations_heading).max(1) + 1,
        },
    );
    let count = found.annotations.len();
    let mut changed = false;
    library.edit_text(note, |text| {
        changed = match current_annotation_block(text) {
            Some(now) => now != trim(&block),
            None => !block.is_empty(),
        };
        let old = Properties::of(text)?;
        let mut new = old.clone();
        if !same_count(old.get(settings.prop(Highlights)), count) || changed {
            new.set(settings.prop(Highlights), PropertyValue::Number(count as f64));
        }
        if changed {
            new.set(settings.prop(LastHighlighted), library.clock().today().to_string().into());
        }
        // The status only moves when there is something to review.
        if let Some(status) = next_status(&settings, old.get(settings.prop(Status))).filter(|_| count > 0) {
            new.set(settings.prop(Status), status.into());
        }
        if !changed {
            return new.write(&old, text);
        }
        new.write(&old, &apply_annotation_block(text, &block, &settings.annotations_heading))
    })?;
    let (skipped, pages_without_text) = (found.skipped, found.pages_without_text);
    Ok(ExtractSummary { note: note.clone(), pdf, count, changed, skipped, pages_without_text })
}

/// The property holds this count, as a number or as a text; none is as good as 0.
fn same_count(now: &PropertyValue, count: usize) -> bool {
    let now = as_text(now);
    let now = trim(&now);
    if now.is_empty() { count == 0 } else { now.parse() == Ok(count as f64) }
}

/// The status after an extraction, when it is a step forward in the list of statuses.
fn next_status<'a>(settings: &'a Settings, now: &PropertyValue) -> Option<&'a str> {
    let place = |status: &str| settings.statuses.iter().position(|s| s == status);
    let (now, target) = (as_text(now), trim(&settings.status_after_extraction));
    let now = trim(&now);
    let forward = now.is_empty() || matches!((place(now), place(target)), (Some(now), Some(target)) if now < target);
    (!target.is_empty() && forward).then_some(target)
}

/// What an extraction did, on one line.
pub fn describe_extraction(r: &ExtractSummary) -> String {
    let (pdf, note) = (r.pdf.name(), r.note.stem());
    let annotations =
        |n: usize| format!("{n} {}", plural(n, ("annotation", "annotation"), ("annotations", "annotations")));
    let mut parts = vec![match r.count {
        0 => format!("{} {pdf}", tr("no highlights or comments found in", "aucun surlignage ni commentaire dans")),
        n if r.changed => {
            let written = plural(n, ("written to", "écrite dans"), ("written to", "écrites dans"));
            format!("{} {written} {note}", annotations(n))
        }
        n => format!("{note} {} ({})", tr("is up to date", "est à jour"), annotations(n)),
    }];
    if !r.pages_without_text.is_empty() {
        let pages: Vec<String> = r.pages_without_text.iter().map(usize::to_string).collect();
        let why = plural(
            pages.len(),
            (
                "page {} has no text layer (scanned?), so those highlights are embedded as page images",
                "la page {} n'a pas de texte (numérisée ?) : ses surlignages sont montrés par l'image de la page",
            ),
            (
                "pages {} have no text layer (scanned?), so those highlights are embedded as page images",
                "les pages {} n'ont pas de texte (numérisées ?) : leurs surlignages sont montrés par l'image de la page",
            ),
        );
        parts.push(why.replace("{}", &pages.join(", ")));
    }
    if r.skipped > 0 {
        let why = plural(
            r.skipped,
            (
                "{} other annotation (drawings, shapes, or replies to them) skipped",
                "{} autre annotation laissée de côté (dessin, forme, ou réponse à l'un d'eux)",
            ),
            (
                "{} other annotations (drawings, shapes, or replies to them) skipped",
                "{} autres annotations laissées de côté (dessins, formes, ou réponses à ceux-ci)",
            ),
        );
        parts.push(why.replace("{}", &r.skipped.to_string()));
    }
    format!("{}.", parts.join(tr("; ", " ; ")))
}
