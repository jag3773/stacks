//! The commands of the research library.

use super::*;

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
        s::<LibrarySettings>()
            .does(|this, window, cx| this.open_settings(Some(settings_page::Section::Library), window, cx))
            .label(tr("Library settings", "Réglages de la bibliothèque"))
            .icon("gear.svg")
            .group(Library),
    ]
}
