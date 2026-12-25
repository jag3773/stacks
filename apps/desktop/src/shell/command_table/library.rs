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
        s::<CreateLibraryList>()
            .does(|this, window, cx| this.create_library_list(window, cx))
            .label(tr("Create base", "Créer la base de la bibliothèque"))
            .icon("table.svg")
            .group(Library)
            .also("library bibliothèque")
            .help(tr("Create the library's list, a .base file", "Créer la liste de la bibliothèque, un fichier .base"))
            .edit(),
        s::<ShowLibrary>()
            .does(|this, window, cx| this.show_library(window, cx))
            .label(tr("Show the library", "Afficher la bibliothèque"))
            .icon("i-book.svg")
            .group(Library)
            .help(tr("The library: the list of your sources", "La bibliothèque : la liste de vos sources"))
            .edit()
            .key("secondary-shift-y"),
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
        s::<LibrarySettings>()
            .does(|this, window, cx| this.open_settings(Some(settings_page::Section::Library), window, cx))
            .label(tr("Library settings", "Réglages de la bibliothèque"))
            .icon("gear.svg")
            .group(Library),
    ]
}
