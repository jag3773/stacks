//! The commands of the research library.

use super::*;
use library_citations::Form;

pub(super) fn rows() -> Vec<CommandSpec> {
    vec![
        s::<AddSource>()
            .does(|this, window, cx| this.add_source(window, cx))
            .label(tr("Add reference", "Ajouter une référence"))
            .icon("i-book.svg")
            .group(Library)
            .also("source doi isbn")
            .help(tr(
                "Add a source to the library, from its DOI, ISBN, address or title",
                "Ajouter une source à la bibliothèque, depuis son DOI, son ISBN, son adresse ou son titre",
            ))
            .edit()
            .key("secondary-shift-a"),
        s::<NewReference>()
            .does(|this, window, cx| this.new_reference("", "", window, cx))
            .label(tr("New reference without a lookup", "Nouvelle référence sans recherche"))
            .icon("file-plus.svg")
            .group(Library)
            .help(tr("New reference, entered by hand", "Nouvelle référence, saisie à la main"))
            .edit(),
        s::<InsertCitation>()
            .does(|this, window, cx| this.insert_citation(window, cx))
            .label(tr("Insert citation", "Insérer une citation"))
            .icon("c-quote.svg")
            .group(Library)
            .also("cite source")
            .help(tr(
                "Cite one source or several where the cursor is; or type [@ in the note",
                "Citer une source ou plusieurs à l'endroit du curseur ; ou tapez [@ dans la note",
            ))
            .edit()
            .key_in("secondary-alt-k", ctx::EDITOR),
        s::<InsertBibliography>()
            .does(|this, window, cx| this.insert_bibliography(window, cx))
            .label(tr("Insert or refresh the bibliography", "Insérer ou actualiser la bibliographie"))
            .icon("c-quote.svg")
            .group(Library)
            .also("works cited références")
            .help(tr(
                "Write at the end of the note the bibliography of what it cites, or write it again",
                "Écrire à la fin de la note la bibliographie de ce qu'elle cite, ou la récrire",
            ))
            .edit(),
        s::<CopyCitation>()
            .does(|this, window, cx| this.copy_citation_here(window, cx))
            .label(tr(
                "Copy formatted citation for current reference",
                "Copier la citation mise en forme de la référence ouverte",
            ))
            .icon("copy.svg")
            .group(Library)
            .also("style csl")
            .help(tr(
                "Copy the citation of the open reference, in the style of the settings",
                "Copier la citation de la référence ouverte, dans le style des réglages",
            ))
            .edit(),
        s::<CopyBibliography>()
            .does(|this, window, cx| this.copy_bibliography_here(Form::Text, window, cx))
            .label(tr("Copy formatted bibliography", "Copier la bibliographie mise en forme"))
            .icon("copy.svg")
            .group(Library)
            .also("style csl works cited")
            .help(tr(
                "Copy the bibliography of the open note or list: a source, or all that is cited or listed",
                "Copier la bibliographie de la note ou de la liste ouverte : une source, ou tout ce qui y est cité ou listé",
            ))
            .edit(),
        s::<CopyBibliographyMarkdown>()
            .does(|this, window, cx| this.copy_bibliography_here(Form::Markdown, window, cx))
            .label(tr("Copy bibliography as Markdown", "Copier la bibliographie en Markdown"))
            .icon("copy.svg")
            .group(Library)
            .help(tr("The same bibliography, in Markdown", "La même bibliographie, en Markdown"))
            .edit(),
        s::<CopyPandoc>()
            .does(|this, _, cx| this.copy_pandoc(cx))
            .label(tr("Copy citekey as Pandoc citation", "Copier la clé comme citation Pandoc"))
            .icon("copy.svg")
            .group(Library)
            .help(tr("Copy the open reference as [@citekey]", "Copier la référence ouverte sous la forme [@clé]"))
            .edit(),
        s::<CopyEntry>()
            .does(|this, window, cx| this.copy_entry(window, cx))
            .label(tr(
                "Copy bibliography entry for current reference",
                "Copier l'entrée de bibliographie de la référence ouverte",
            ))
            .icon("copy.svg")
            .group(Library)
            .also("bibtex biblatex csl json")
            .help(tr(
                "Copy the open reference in the format of the bibliography file",
                "Copier la référence ouverte dans le format du fichier de bibliographie",
            ))
            .edit(),
        s::<ImportZotero>()
            .does(|this, window, cx| this.import_sources(true, window, cx))
            .label(tr("Import from Zotero (Better BibTeX JSON)", "Importer depuis Zotero (JSON de Better BibTeX)"))
            .icon("c-file.svg")
            .group(Library)
            .help(tr(
                "Bring a Zotero library in, or complete what is here: a preview says what will change",
                "Faire entrer une bibliothèque Zotero, ou compléter ce qui est là : un aperçu dit ce qui changera",
            ))
            .edit(),
        s::<ImportFile>()
            .does(|this, window, cx| this.import_sources(false, window, cx))
            .label(tr(
                "Import bibliography file (CSL-JSON, BibTeX, RIS)",
                "Importer un fichier de bibliographie (CSL-JSON, BibTeX, RIS)",
            ))
            .icon("c-file.svg")
            .group(Library)
            .also("biblatex mendeley endnote")
            .help(tr(
                "Bring in the references of a file of your vault: a preview says what will change",
                "Faire entrer les références d'un fichier du coffre : un aperçu dit ce qui changera",
            ))
            .edit(),
        s::<UndoImport>()
            .does(|this, window, cx| this.ask_undo_import(window, cx))
            .label(tr("Undo last import", "Annuler le dernier import"))
            .icon("c-undo.svg")
            .group(Library)
            .help(tr(
                "Give the notes the text they had before the last import",
                "Rendre aux notes le texte qu'elles avaient avant le dernier import",
            ))
            .edit(),
        s::<ExportBibliography>()
            .does(|this, window, cx| this.export_bibliography(window, cx))
            .label(tr("Export bibliography", "Exporter la bibliographie"))
            .icon("c-up.svg")
            .group(Library)
            .also("bibtex biblatex csl json pandoc")
            .help(tr(
                "Write the bibliography file of the settings, for Pandoc, Quarto or LaTeX",
                "Écrire le fichier de bibliographie des réglages, pour Pandoc, Quarto ou LaTeX",
            ))
            .edit(),
        s::<ShowLibrary>()
            .does(|this, window, cx| this.show_library(window, cx))
            .label(tr("Show the library", "Afficher la bibliothèque"))
            .icon("i-book.svg")
            .group(Library)
            .also("library bibliothèque")
            .help(tr("The library: the list of your sources", "La bibliothèque : la liste de vos sources"))
            .edit()
            .key("secondary-shift-y"),
        s::<CreateLibraryList>()
            .does(|this, window, cx| this.create_library_list(window, cx))
            .label(tr("Create the library's list", "Créer la liste de la bibliothèque"))
            .icon("table.svg")
            .group(Library)
            .also("base")
            .help(tr("Create the library's list, a .base file", "Créer la liste de la bibliothèque, un fichier .base"))
            .edit(),
        s::<ShowInbox>()
            .does(|this, window, cx| this.show_inbox(window, cx))
            .label(tr("Show the inbox", "Afficher la boîte de réception"))
            .icon("i-inbox.svg")
            .group(Library)
            .help(tr(
                "The inbox: what waits to be filed in the library",
                "La boîte de réception : ce qui attend d'être rangé dans la bibliothèque",
            ))
            .edit()
            .key("secondary-alt-i"),
        s::<CompleteNote>()
            .does(|this, window, cx| this.complete_note(window, cx))
            .label(tr("Complete current reference", "Compléter la référence ouverte"))
            .icon("sync.svg")
            .group(Library)
            .also("doi isbn lookup")
            .help(tr(
                "Complete the open reference from its DOI, ISBN or address",
                "Compléter la référence ouverte depuis son DOI, son ISBN ou son adresse",
            ))
            .edit(),
        s::<ProcessInbox>()
            .does(|this, window, cx| this.process_inbox(window, cx))
            .label(tr("Process inbox now", "Traiter la boîte de réception"))
            .icon("i-inbox.svg")
            .group(Library)
            .help(tr("File everything that waits in the inbox", "Ranger tout ce qui attend dans la boîte de réception"))
            .edit(),
        s::<FindPdf>()
            .does(|this, window, cx| this.find_pdf(window, cx))
            .label(tr("Find PDF for current reference", "Trouver le PDF de la référence ouverte"))
            .icon("search.svg")
            .group(Library)
            .help(tr(
                "Find an open copy of the PDF of the open reference",
                "Trouver une copie en libre accès du PDF de la référence ouverte",
            ))
            .edit(),
        s::<ExtractHighlights>()
            .does(|this, window, cx| this.extract_note(window, cx))
            .label(tr("Extract annotations for current note", "Extraire les annotations de la note ouverte"))
            .icon("c-highlight.svg")
            .group(Library)
            .also("highlights surlignages pdf")
            .help(tr(
                "Write the highlights of its PDF in the open reference",
                "Écrire dans la référence ouverte les surlignages de son PDF",
            ))
            .edit(),
        s::<SendToTablet>()
            .does(|this, window, cx| this.send_to_tablet(window, cx))
            .label(tr("Send PDF to tablet folder", "Envoyer le PDF sur la tablette"))
            .icon("c-up.svg")
            .group(Library)
            .help(tr(
                "Send the PDF of the open reference to the tablet folder",
                "Envoyer le PDF de la référence ouverte dans le dossier de la tablette",
            ))
            .edit(),
        s::<CheckTablet>()
            .does(|this, window, cx| this.check_tablet(window, cx))
            .label(tr("Check tablet folder for returned PDFs", "Chercher les PDF revenus de la tablette"))
            .icon("c-down.svg")
            .group(Library)
            .help(tr("Bring back the PDFs that changed on the tablet", "Rapporter les PDF modifiés sur la tablette"))
            .edit(),
        s::<ShowTablet>()
            .does(|this, window, cx| this.show_tablet(window, cx))
            .label(tr("Show what was sent to the tablet", "Afficher ce qui est sur la tablette"))
            .icon("c-outline.svg")
            .group(Library)
            .help(tr(
                "The PDFs sent to the tablet, and those that came back",
                "Les PDF envoyés sur la tablette, et ceux qui en sont revenus",
            ))
            .edit(),
        s::<RefreshReference>()
            .does(|this, window, cx| this.refresh_here(window, cx))
            .label(tr("Refresh metadata from ISBN, DOI or URL", "Actualiser les métadonnées depuis l'ISBN, le DOI ou l'adresse"))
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
        s::<LibrarySettings>()
            .does(|this, window, cx| this.open_settings(Some(settings_page::Section::Library), window, cx))
            .label(tr("Library settings", "Réglages de la bibliothèque"))
            .icon("gear.svg")
            .group(Library),
    ]
}
