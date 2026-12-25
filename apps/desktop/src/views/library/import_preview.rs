//! What an import would do, counted: the page of its dialog before anything is written.

use ::library::importers::plan::ImportPlan;
use gpui::{Div, div, prelude::*};
use logic::lang::{number, plural, tr};

use super::dialog::label;
use crate::ui::theme::Theme;

/// Problems of the file shown here; the report has them all.
const PROBLEMS: usize = 10;

/// The counts, without those that are nothing.
fn counts(plan: &ImportPlan, zotero: bool) -> Vec<String> {
    let r = &plan.report;
    let renamed = r.key_changes.iter().filter(|change| change.renamed).count();
    let line = |n: usize, en: (&'static str, &'static str), fr: (&'static str, &'static str)| {
        (n > 0).then(|| format!("{} {}", number(n), plural(n, (en.0, fr.0), (en.1, fr.1))))
    };
    let of = |z, file| if zotero { z } else { file };
    let items = line(
        r.items,
        ("reference in the file", "references in the file"),
        ("référence dans le fichier", "références dans le fichier"),
    );
    let mut lines = vec![items.map(|line| format!("{line} ({})", plan.source))];
    lines.push(line(
        plan.updates.len(),
        ("note to complete", "notes to complete"),
        ("note à compléter", "notes à compléter"),
    ));
    lines.extend(r.matched.iter().map(|(by, n)| {
        line(*n, ("found by", "found by"), ("trouvée par", "trouvées par"))
            .map(|line| format!("{line}{}{}", tr(" ", " : "), by.label()))
    }));
    lines.extend([
        line(plan.creates.len(), ("note to create", "notes to create"), ("note à créer", "notes à créer")),
        line(
            renamed,
            ("note to rename to its current citekey", "notes to rename to their current citekeys"),
            ("note à renommer selon sa clé actuelle", "notes à renommer selon leur clé actuelle"),
        ),
        line(
            r.key_changes.len() - renamed,
            ("note keeps another name than its citekey", "notes keep another name than their citekeys"),
            ("note garde un autre nom que sa clé", "notes gardent un autre nom que leur clé"),
        ),
        line(
            r.duplicate_records.len(),
            of(
                ("double in Zotero, not created", "doubles in Zotero, not created"),
                ("possible double of a note, not created", "possible doubles of notes, not created"),
            ),
            of(
                ("doublon dans Zotero, non créé", "doublons dans Zotero, non créés"),
                ("doublon possible d'une note, non créé", "doublons possibles de notes, non créés"),
            ),
        ),
        line(
            r.not_created.len(),
            ("reference without a note, not created", "references without a note, not created"),
            ("référence sans note, non créée", "références sans note, non créées"),
        ),
        line(
            r.duplicate_notes.len(),
            ("second note of a source, to merge by hand", "second notes of a source, to merge by hand"),
            (
                "deuxième note d'une source, à fusionner à la main",
                "deuxièmes notes d'une source, à fusionner à la main",
            ),
        ),
        line(
            r.group_notes.len(),
            ("note of a group library, left alone", "notes of a group library, left alone"),
            (
                "note d'une bibliothèque de groupe, laissée telle quelle",
                "notes d'une bibliothèque de groupe, laissées telles quelles",
            ),
        ),
        line(
            r.missing_from_export.len(),
            ("note whose Zotero item is not in the file", "notes whose Zotero items are not in the file"),
            (
                "note dont l'élément Zotero n'est pas dans le fichier",
                "notes dont l'élément Zotero n'est pas dans le fichier",
            ),
        ),
        line(
            r.repaired_notes.len(),
            ("note with broken properties, to repair", "notes with broken properties, to repair"),
            ("note aux propriétés illisibles, à réparer", "notes aux propriétés illisibles, à réparer"),
        ),
        line(
            r.attachments_not_in_vault.len(),
            (
                "file that is not in the vault: listed, not copied",
                "files that are not in the vault: listed, not copied",
            ),
            ("fichier absent du coffre : listé, non copié", "fichiers absents du coffre : listés, non copiés"),
        ),
        line(
            r.unmapped.len(),
            ("field not imported", "fields not imported"),
            ("champ non importé", "champs non importés"),
        ),
    ]);
    lines.into_iter().flatten().collect()
}

pub fn page(plan: &ImportPlan, zotero: bool, t: Theme) -> Div {
    let problems = &plan.report.diagnostics;
    let row = |line: String| div().child(line);
    let shown = problems.iter().take(PROBLEMS).map(|d| row(format!("{}{}{}", d.record, tr(": ", " : "), d.problem)));
    let more = problems.len().saturating_sub(PROBLEMS);
    let wrong = tr("Problems in the file", "Problèmes dans le fichier");
    div()
        .debug_selector(|| "import-preview".into())
        .flex()
        .flex_col()
        .gap(t.px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.px(4.))
                .children(counts(plan, zotero).into_iter().map(row)),
        )
        .when(!problems.is_empty(), |d| {
            let more = (more > 0).then(|| {
                row(format!("{} {}", number(more), tr("more, in the report", "autres, dans le compte rendu")))
            });
            let list = div().flex().flex_col().gap(t.px(4.)).child(label(wrong, t)).children(shown).children(more);
            d.child(list.debug_selector(|| "import-problems".into()))
        })
        .child(div().text_color(t.soft).child(tr(
            "The text of your notes stays as it is. A report note lists everything, and a backup lets you undo the import.",
            "Le texte de vos notes reste tel quel. Une note de compte rendu liste tout, et une sauvegarde permet d'annuler l'import.",
        )))
}

#[cfg(test)]
mod tests {
    use ::library::importers::plan::{KeyChange, MatchedBy};
    use store::VaultPath;

    use super::*;

    #[test]
    fn only_what_there_is_is_counted() {
        let mut plan = ImportPlan { source: "RIS".into(), ..ImportPlan::default() };
        assert!(counts(&plan, false).is_empty());
        plan.report.items = 2;
        plan.report.matched.insert(MatchedBy::Title, 1);
        let note = VaultPath::new("a.md").unwrap();
        plan.report.key_changes.push(KeyChange { note, citekey: "b".into(), renamed: true, reason: None });
        assert_eq!(
            counts(&plan, false),
            ["2 références dans le fichier (RIS)", "1 trouvée par : titre", "1 note à renommer selon sa clé actuelle"]
        );
    }
}
