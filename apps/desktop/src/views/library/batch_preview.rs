//! What a batch will change, and what it leaves alone, before anything is written.

use ::library::batch::{BatchAction, BatchPlan};
use gpui::{Div, div, prelude::*};
use logic::{
    lang::{number, tr},
    path::VaultPath,
};

use super::parts::{aside, more};
use crate::ui::theme::Theme;

/// Notes of each list that are drawn.
const SHOWN: usize = 100;

/// What to know of the action before it is done. `sends`: the status also sends the PDFs to the tablet.
pub fn cautions(action: &BatchAction, sends: bool, t: Theme) -> Option<Div> {
    let mut lines = Vec::new();
    match action {
        BatchAction::RegenerateCitekey => lines.push(tr(
            "A note named after its citekey is renamed, and the links to it follow. Citations written as [@citekey] in your drafts are not changed.",
            "Une note qui porte le nom de sa clé est renommée, et les liens vers elle suivent. Les citations écrites [@clé] dans vos brouillons ne changent pas.",
        )),
        BatchAction::Complete => lines.push(tr(
            "Each note with an ISBN, a DOI or an address is looked up online, one after the other. Only empty properties are filled, and notes may be renamed.",
            "Chaque note qui a un ISBN, un DOI ou une adresse est recherchée en ligne, l'une après l'autre. Seules les propriétés vides sont remplies, et des notes peuvent être renommées.",
        )),
        _ => {}
    }
    if sends {
        lines.push(tr(
            "This status also sends the PDF of each note to the tablet folder.",
            "Ce statut envoie aussi le PDF de chaque note dans le dossier de la tablette.",
        ));
    }
    if lines.is_empty() {
        return None;
    }
    let lines = lines.into_iter().map(|line| aside(line, t));
    Some(div().debug_selector(|| "batch-cautions".into()).flex().flex_col().gap(t.px(4.)).children(lines))
}

pub fn lists(plan: &BatchPlan<VaultPath>, t: Theme) -> Div {
    let (todo, skipped) = (plan.todo().count(), plan.skipped().count());
    let list = |name: String, count: usize, lines: Vec<String>| {
        div()
            .flex()
            .flex_col()
            .gap(t.px(2.))
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
            .children(lines.into_iter().map(|line| aside(line, t).truncate()))
            .children(more(count, SHOWN, t))
    };
    let changes = plan.todo().take(SHOWN).map(|note| note.stem().to_string()).collect();
    let left = plan.skipped().take(SHOWN).map(|(note, why)| format!("{} · {why}", note.stem())).collect();
    let named = |what: &str, count| format!("{what} ({})", number(count));
    div()
        .debug_selector(|| "batch-preview".into())
        .flex()
        .flex_col()
        .gap(t.px(12.))
        .when(todo > 0, |d| d.child(list(named(tr("To change", "À modifier"), todo), todo, changes)))
        .when(skipped > 0, |d| {
            d.child(list(named(tr("Left as they are", "Laissées telles quelles"), skipped), skipped, left))
        })
        .when(todo + skipped == 0, |d| d.child(tr("No note here.", "Aucune note ici.")))
}
