//! The library's settings as the settings page shows them: one entry each, with how its text is read, checked and
//! put in `Settings`.

use ::library::{
    annotations::parse_color_map,
    bibliography::parse_filter,
    citekey::parse_pattern,
    settings::{BibFormat, CiteFormat, Settings, setting_path},
};
use logic::lang::{colon, quoted, tr};
use store::VaultPath;

/// A text in both languages.
type Said = (&'static str, &'static str);

/// What can be chosen: what `set` takes, and what is shown.
type Choices = fn(&Settings) -> Vec<(String, String)>;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Switch,
    /// A switch of what the app does by itself, that `app.automations` holds off.
    Automatic,
    Choice(Choices),
    Text,
    /// Several lines.
    Lines,
    /// A folder of the computer.
    Folder,
}

/// One setting. Its value is a text: `on` or `off` for a switch.
pub(super) struct Spec {
    pub(super) key: &'static str,
    pub(super) group: Said,
    pub(super) name: Said,
    /// What it changes; empty when the name says it all.
    pub(super) line: Said,
    pub(super) kind: Kind,
    pub(super) get: fn(&Settings) -> String,
    pub(super) set: fn(&mut Settings, &str),
    /// Why a text cannot be this setting.
    pub(super) check: fn(&str) -> Result<(), String>,
}

const ALONE: Said = ("Automatic work", "Travail automatique");
const FOLDERS: Said = ("Folders", "Dossiers");
const NAMES: Said = ("Names", "Noms");
const NOTES: Said = ("Notes", "Notes");
const INBOX: Said = ("Inbox and completion", "Réception et complétion");
const LOOKUPS: Said = ("Lookups", "Recherches");
const BIBLIOGRAPHY: Said = ("Bibliography", "Bibliographie");
const CITATIONS: Said = ("Citations", "Citations");
const HIGHLIGHTS: Said = ("Highlights", "Surlignages");
const TABLET: Said = ("Tablet", "Tablette");
const HEALTH: Said = ("Health", "État de la bibliothèque");
const LIST: Said = ("The library's list", "La liste de la bibliothèque");
pub(super) const PROPERTIES: Said = ("Properties of a source", "Propriétés d'une source");

fn any(_: &str) -> Result<(), String> {
    Ok(())
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.into()
}

fn listed(list: &[String]) -> String {
    list.join(", ")
}

fn items(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|item| !item.is_empty()).map(String::from).collect()
}

fn statuses(settings: &Settings) -> Vec<(String, String)> {
    settings.statuses.iter().map(|status| (status.clone(), status.clone())).collect()
}

fn statuses_or_none(settings: &Settings) -> Vec<(String, String)> {
    let none = (String::new(), tr("None", "Aucun").to_string());
    std::iter::once(none).chain(statuses(settings)).collect()
}

/// The place of the chosen one in `all`, for a choice that is not a text.
fn at<T: PartialEq>(all: &[T], chosen: T) -> String {
    all.iter().position(|one| *one == chosen).unwrap_or(0).to_string()
}

fn numbered<T: Copy>(all: &[T], label: fn(T) -> &'static str) -> Vec<(String, String)> {
    all.iter().enumerate().map(|(at, one)| (at.to_string(), label(*one).to_string())).collect()
}

fn chosen<T: Copy>(all: &[T], text: &str) -> Option<T> {
    all.get(text.parse::<usize>().ok()?).copied()
}

/// A path of the vault, or nothing.
fn path(text: &str) -> Result<(), String> {
    let hidden = tr("the app does not read a hidden folder", "l'app ne lit pas un dossier caché");
    match setting_path(text) {
        Some(path) if path.is_hidden() => Err(colon(quoted(path), hidden)),
        Some(_) => Ok(()),
        None if text.trim().is_empty() => Ok(()),
        None => Err(VaultPath::new(text.trim()).map_or_else(|e| e.to_string(), |_| needed_folder())),
    }
}

fn needed_folder() -> String {
    tr("Give a folder of the vault.", "Donnez un dossier du coffre.").into()
}

fn needed_path(text: &str) -> Result<(), String> {
    if setting_path(text).is_none() && text.trim().is_empty() { Err(needed_folder()) } else { path(text) }
}

fn needed(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        Err(tr("This cannot be empty.", "Ce réglage ne peut pas être vide.").into())
    } else {
        Ok(())
    }
}

fn pattern(text: &str) -> Result<(), String> {
    needed(text)?;
    parse_pattern(text).map(|_| ()).map_err(|e| e.to_string())
}

fn filter(text: &str) -> Result<(), String> {
    if text.trim().is_empty() || parse_filter(text).is_some() {
        return Ok(());
    }
    Err(tr("Write it as \"property: value, value\".", "Écrivez-le ainsi : « propriété: valeur, valeur ».").into())
}

fn colors(text: &str) -> Result<(), String> {
    match parse_color_map(text).1 {
        bad if bad.is_empty() => Ok(()),
        bad => Err(format!("{} {}", tr("Not understood:", "Non compris :"), bad.join(" · "))),
    }
}

fn days(text: &str) -> Result<(), String> {
    let whole = text.trim().parse::<u32>().map(|_| ());
    whole.map_err(|_| tr("Give a whole number, 0 or more.", "Donnez un nombre entier, 0 ou plus.").into())
}

fn outside_folder(text: &str) -> Result<(), String> {
    let folder = std::path::Path::new(text.trim());
    // ponytail: one look at the disk, on the UI thread, when the text is saved.
    if text.trim().is_empty() || (folder.is_absolute() && folder.is_dir()) {
        return Ok(());
    }
    Err(tr("There is no such folder on this computer.", "Ce dossier n'existe pas sur cet ordinateur.").into())
}

/// An entry. `$field` is a text, unless what follows says how it is read and written.
macro_rules! spec {
    ($key:literal $group:ident $name:expr, $line:expr, $kind:expr, $check:expr, $field:ident) => {
        spec!($key $group $name, $line, $kind, $check, |s| s.$field.clone(), |s, v| s.$field = v.trim().to_string())
    };
    ($key:literal $group:ident $name:expr, $line:expr, $kind:expr, on $field:ident $(. $more:ident)?) => {
        spec!($key $group $name, $line, $kind, any, |s| on_off(s.$field$(.$more)?), |s, v| s.$field$(.$more)? = v == "on")
    };
    ($key:literal $group:ident $name:expr, $line:expr, $kind:expr, $check:expr, list $field:ident) => {
        spec!($key $group $name, $line, $kind, $check, |s| listed(&s.$field), |s, v| s.$field = items(v))
    };
    ($key:literal $group:ident $name:expr, $line:expr, $kind:expr, $check:expr, $get:expr, $set:expr) => {
        Spec { key: $key, group: $group, name: $name, line: $line, kind: $kind, get: $get, set: $set, check: $check }
    };
}

use Kind::*;

#[rustfmt::skip]
pub(super) const TABLE: &[Spec] = &[
    spec!("automations" ALONE ("File, complete and export by itself", "Ranger, compléter et exporter sans demander"),
        ("Off, the app touches the library only when you ask it to.", "Désactivé, l'app ne touche à la bibliothèque que si vous le demandez."),
        Switch, on app.automations),
    spec!("references-folder" FOLDERS ("References folder", "Dossier des références"),
        ("Where the note of each source is.", "Où est la note de chaque source."), Text, needed_path, references_folder),
    spec!("attachments-folder" FOLDERS ("Attachments folder", "Dossier des pièces jointes"),
        ("Where PDFs and other files of the sources go.", "Où vont les PDF et les autres fichiers des sources."), Text, path, attachments_folder),
    spec!("inbox-folder" FOLDERS ("Inbox folder", "Dossier de la boîte de réception"),
        ("Drop PDFs, EPUBs and clipped pages here to have them filed. Empty: no inbox.", "Déposez-y PDF, EPUB et pages web pour les faire ranger. Vide : pas de boîte."), Text, path, inbox_folder),
    spec!("preferred-formats" FOLDERS ("Preferred formats", "Formats préférés"),
        ("When a source has several files, the first of these is its main one.", "Quand une source a plusieurs fichiers, le premier de ceux-ci est le principal."), Text, any, list preferred_formats),
    spec!("citekey-pattern" NAMES ("Citekey pattern", "Modèle des clés de citation"),
        ("In the terms of Better BibTeX: auth.lower + shorttitle(3, 3) + year.", "Dans les termes de Better BibTeX : auth.lower + shorttitle(3, 3) + year."), Text, pattern, citekey_pattern),
    spec!("filename-format" NAMES ("Name of a note", "Nom d'une note"),
        ("{{citekey}}, {{title}}, {{year}} and {{author}} are filled in.", "{{citekey}}, {{title}}, {{year}} et {{author}} sont remplacés."), Text, needed, filename_format),
    spec!("attachment-filename-format" NAMES ("Name of an attachment", "Nom d'une pièce jointe"),
        ("The same words are filled in.", "Les mêmes mots sont remplacés."), Text, needed, attachment_filename_format),
    spec!("template-path" NOTES ("Template of a source's note", "Modèle de la note d'une source"),
        ("A note of the vault. Empty: the built-in one.", "Une note du coffre. Vide : le modèle intégré."), Text, path, template_path),
    spec!("authors-as-links" NOTES ("Write people as links", "Écrire les personnes en liens"),
        ("[[Andy Clark]] rather than Andy Clark.", "[[Andy Clark]] plutôt qu'Andy Clark."), Switch, on authors_as_links),
    spec!("statuses" NOTES ("Reading statuses", "États de lecture"),
        ("In reading order, with commas between them.", "Dans l'ordre de lecture, séparés par des virgules."), Text, needed, list statuses),
    spec!("default-status" NOTES ("Status of a new source", "État d'une nouvelle source"), ("", ""), Choice(statuses), any, default_status),
    spec!("clip-status" NOTES ("Status of a clipped page", "État d'une page découpée"), ("", ""), Choice(statuses), any, clip_status),
    spec!("process-inbox" INBOX ("File what arrives in the inbox", "Ranger ce qui arrive dans la boîte"), ("", ""), Automatic, on process_inbox_automatically),
    spec!("complete-on-edit" INBOX ("Complete a source when its DOI, ISBN or address changes", "Compléter une source quand son DOI, son ISBN ou son adresse change"), ("", ""), Automatic, on complete_on_property_edit),
    spec!("url-properties" INBOX ("Properties that hold a clipped page's address", "Propriétés qui portent l'adresse d'une page"),
        ("With commas between them.", "Séparées par des virgules."), Text, any, list url_properties),
    spec!("crossref-mailto" LOOKUPS ("Your email, for Crossref and Unpaywall", "Votre adresse, pour Crossref et Unpaywall"),
        ("Sent to both with each lookup, and only if you fill it in. Unpaywall needs it to look for PDFs.", "Envoyée aux deux à chaque recherche, et seulement si vous la donnez. Unpaywall l'exige pour chercher des PDF."), Text, any, crossref_mailto),
    spec!("export-format" BIBLIOGRAPHY ("Format", "Format"), ("", ""), Choice(|_| numbered(&BibFormat::ALL, BibFormat::label)), any,
        |s| at(&BibFormat::ALL, s.export_format),
        |s, v| if let Some(format) = chosen(&BibFormat::ALL, v) {
            // The file keeps its name, with the extension of the format.
            if let Some(name) = s.export_path.strip_suffix(s.export_format.extension()).filter(|name| name.ends_with('.')) {
                s.export_path = format!("{name}{}", format.extension());
            }
            s.export_format = format;
        }),
    spec!("export-path" BIBLIOGRAPHY ("File", "Fichier"),
        ("Where the bibliography is written, in the vault.", "Où la bibliographie est écrite, dans le coffre."), Text, needed_path, export_path),
    spec!("export-filter" BIBLIOGRAPHY ("Only these sources", "Seulement ces sources"),
        ("As \"status: reading, processed\". Empty: all of them.", "Par exemple « status: reading, processed ». Vide : toutes."), Text, filter, export_filter),
    spec!("auto-export" BIBLIOGRAPHY ("Write it again when a source changes", "La réécrire quand une source change"), ("", ""), Automatic, on auto_export),
    spec!("cite-format" CITATIONS ("How a citation is inserted", "Comment une citation est insérée"), ("", ""), Choice(|_| numbered(&CiteFormat::ALL, CiteFormat::label)), any,
        |s| at(&CiteFormat::ALL, s.cite_format),
        |s, v| s.cite_format = chosen(&CiteFormat::ALL, v).unwrap_or(s.cite_format)),
    spec!("cite-ask-locator" CITATIONS ("Ask for a page", "Demander une page"), ("", ""), Switch, on cite_ask_locator),
    spec!("citation-style" CITATIONS ("Citation style", "Style de citation"),
        ("A .csl file of the vault. Empty: Chicago, author and date.", "Un fichier .csl du coffre. Vide : Chicago, auteur et date."), Text, path, citation_style),
    spec!("citation-locale" CITATIONS ("Language of the citations", "Langue des citations"),
        ("A CSL locale file of the vault. Empty: American English.", "Un fichier de langue CSL du coffre. Vide : anglais américain."), Text, path, citation_locale),
    spec!("annotations-heading" HIGHLIGHTS ("Heading of the highlights in a note", "Titre des surlignages dans une note"), ("", ""), Text, needed, annotations_heading),
    spec!("color-map" HIGHLIGHTS ("What each colour means", "Ce que dit chaque couleur"),
        ("One to a line: color: callout, Label.", "Une par ligne : couleur: encadré, Étiquette."), Lines, colors, color_map),
    spec!("status-after-extraction" HIGHLIGHTS ("Status once highlights are written", "État une fois les surlignages écrits"),
        ("Only forward in the list of statuses.", "Seulement vers l'avant dans la liste des états."), Choice(statuses_or_none), any, status_after_extraction),
    spec!("extract-on-save" HIGHLIGHTS ("Take the highlights when a PDF is saved", "Prendre les surlignages quand un PDF est enregistré"), ("", ""), Automatic, on extract_on_pdf_save),
    spec!("pre-extraction-command" HIGHLIGHTS ("Command to run on a PDF first", "Commande à lancer d'abord sur un PDF"),
        ("A program of this computer, run for each PDF: {in} and {out} are its files. To expand every highlight to its paragraph: parabloom {in} {out}. Empty: none.", "Un programme de cet ordinateur, lancé pour chaque PDF : {in} et {out} sont ses fichiers. Pour étendre chaque surlignage à son paragraphe : parabloom {in} {out}. Vide : aucun."), Text, any, pre_extraction_command),
    spec!("tablet-folder" TABLET ("Tablet folder", "Dossier de la tablette"),
        ("A folder outside the vault, that a reading app syncs. Empty: none.", "Un dossier hors du coffre, qu'une app de lecture synchronise. Vide : aucun."), Folder, outside_folder, tablet_folder),
    spec!("send-status" TABLET ("Status that sends a PDF there", "État qui y envoie un PDF"), ("", ""), Choice(statuses_or_none), any, send_status),
    spec!("return-status" TABLET ("Status of a PDF that comes back", "État d'un PDF qui en revient"), ("", ""), Choice(statuses_or_none), any, return_status),
    spec!("tablet-adopt" TABLET ("Also bring back PDFs the app did not send", "Reprendre aussi les PDF que l'app n'a pas envoyés"),
        ("Matched by their file name.", "Reconnus à leur nom de fichier."), Switch, on tablet_adopt_unknown),
    spec!("stale-days" HEALTH ("Days before a source is reported as waiting", "Jours avant de signaler une source en attente"),
        ("0: never.", "0 : jamais."), Text, days, |s| s.health_stale_days.to_string(), |s, v| s.health_stale_days = v.trim().parse::<u32>().map_or(s.health_stale_days, f64::from)),
    spec!("stale-statuses" HEALTH ("Statuses it watches", "États surveillés"),
        ("With commas between them. Empty: all.", "Séparés par des virgules. Vide : tous."), Text, any, list health_stale_statuses),
    spec!("library-base" LIST ("File of the list", "Fichier de la liste"),
        ("A .base file of the vault: what \"Library\" opens.", "Un fichier .base du coffre : ce que « Bibliothèque » ouvre."), Text, path, library_base),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_takes_back_what_it_shows() {
        let settings = Settings::default();
        for spec in TABLE {
            let mut same = settings.clone();
            let text = (spec.get)(&settings);
            (spec.set)(&mut same, &text);
            assert_eq!(same, settings, "{}", spec.key);
            assert_eq!((spec.check)(&text), Ok(()), "{}", spec.key);
        }
    }

    #[test]
    fn what_cannot_be_a_setting_is_refused() {
        let check = |key: &str, text: &str| (TABLE.iter().find(|s| s.key == key).unwrap().check)(text);
        for (key, text) in [
            ("references-folder", ""),
            ("references-folder", "/"),
            ("references-folder", "../ailleurs"),
            ("inbox-folder", ".obsidian/inbox"),
            ("citekey-pattern", "auteur?"),
            ("export-filter", "reading"),
            ("stale-days", "1,5"),
            ("stale-days", "-1"),
            ("tablet-folder", "tablette"),
            ("color-map", "jaune"),
        ] {
            assert!(check(key, text).is_err(), "{key} takes « {text} »");
        }
        assert!(check("inbox-folder", "").is_ok());
    }

    #[test]
    fn the_bibliography_file_takes_the_extension_of_its_format() {
        let mut settings = Settings { export_path: "Bib/tout.json".into(), ..Settings::default() };
        let format = TABLE.iter().find(|spec| spec.key == "export-format").unwrap();
        (format.set)(&mut settings, "1");
        assert_eq!((settings.export_path.as_str(), settings.export_format), ("Bib/tout.bib", BibFormat::BibLatex));
    }
}
