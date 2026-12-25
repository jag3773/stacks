//! The commands that keep the research library in order.

use super::*;

pub(super) fn rows() -> Vec<CommandSpec> {
    vec![
        s::<AnswerMessage>()
            .does(|this, window, cx| this.answer_message(window, cx))
            .label(tr("Do what the last message offers", "Faire ce que propose le dernier message"))
            .icon("c-undo.svg")
            .group(Library)
            .also("undo review annuler examiner toast")
            .help(tr(
                "Press the button of the last message: undo, review or show",
                "Appuyer sur le bouton du dernier message : annuler, examiner ou afficher",
            ))
            .edit(),
        s::<RefreshReference>()
            .does(|this, window, cx| this.refresh_here(window, cx))
            .label(tr(
                "Refresh metadata from ISBN, DOI or URL",
                "Actualiser les métadonnées depuis l'ISBN, le DOI ou l'adresse",
            ))
            .icon("sync.svg")
            .group(Library)
            .also("update lookup mettre à jour")
            .help(tr(
                "Look the open reference up again, and choose what to change in it",
                "Rechercher à nouveau la référence ouverte, et choisir ce qui change",
            ))
            .edit(),
        s::<NewCitekey>()
            .does(|this, window, cx| this.new_citekey_here(window, cx))
            .label(tr("Regenerate citekey for current note", "Régénérer la clé de la note ouverte"))
            .icon("sync.svg")
            .group(Library)
            .also("citekey clé de citation")
            .help(tr(
                "Make the citekey of the open reference again; the links to it follow",
                "Refaire la clé de la référence ouverte ; les liens vers elle suivent",
            ))
            .edit(),
        s::<BatchEdit>()
            .does(|this, window, cx| this.batch_here(window, cx))
            .label(tr("Batch edit references", "Modifier des références par lot"))
            .icon("pencil.svg")
            .group(Library)
            .also("status collection statut lot selection sélection")
            .help(tr(
                "Change the status, the collection or the citekey of many references at once",
                "Changer d'un coup le statut, la collection ou la clé de plusieurs références",
            ))
            .edit(),
        s::<CheckLibraryHealth>()
            .does(|this, window, cx| this.open_library_health(window, cx))
            .label(tr("Check library health", "Vérifier la santé de la bibliothèque"))
            .icon("i-health.svg")
            .group(Library)
            .also("report rapport")
            .help(tr(
                "What is wrong in the library, with what puts it right",
                "Ce qui ne va pas dans la bibliothèque, et de quoi y remédier",
            ))
            .edit(),
        s::<RepairAttachments>()
            .does(|this, window, cx| this.repair_links(None, window, cx))
            .label(tr("Repair attachment links", "Réparer les liens vers les pièces jointes"))
            .icon("link.svg")
            .group(Library)
            .also("relink pdf attachments")
            .help(tr(
                "Find again the files that references lost",
                "Retrouver les fichiers que des références ont perdus",
            ))
            .edit(),
        s::<ReviewDuplicates>()
            .does(|this, window, cx| this.review_duplicates(window, cx))
            .label(tr("Review duplicate references", "Examiner les références en double"))
            .icon("copy.svg")
            .group(Library)
            .also("duplicates doublons merge fusionner")
            .help(tr(
                "The sources that several notes describe, to merge",
                "Les sources que plusieurs notes décrivent, à fusionner",
            ))
            .edit(),
        s::<MergeDuplicates>()
            .does(|this, window, cx| this.merge_here(window, cx))
            .label(tr("Merge duplicates of current reference", "Fusionner les doublons de la référence ouverte"))
            .icon("copy.svg")
            .group(Library)
            .also("duplicates doublons")
            .help(tr(
                "Merge the notes that describe the same source as the open one",
                "Fusionner les notes qui décrivent la même source que celle ouverte",
            ))
            .edit(),
    ]
}
