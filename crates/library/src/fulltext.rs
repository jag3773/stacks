//! "Find PDF": an open-access PDF of a reference is looked for, the user chooses where to take it from, and
//! it is downloaded, checked and attached. Only ever on request.

use std::sync::Arc;

use logic::{lang::tr, path::VaultPath};

use crate::{
    attachments::extension_of,
    identifiers::normalize_doi,
    js::trim,
    library::{Library, Naming, Properties, unlink},
    metadata::fulltext::{PdfCandidate, PdfSearch, describe_candidate, download_pdf, find_pdf_candidates},
    properties::PropertyKey,
    text::as_text,
    traits::{Http, LibraryError},
};

/// What the search is made with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Identity {
    doi: Option<String>,
    url: Option<String>,
}

/// The places a PDF of a note may be taken from: at least one, for the user to choose.
#[derive(Clone, Debug)]
pub struct PdfOffer {
    pub note: VaultPath,
    pub search: PdfSearch,
    identity: Identity,
}

#[derive(Clone)]
pub struct FullText {
    library: Library,
    http: Arc<dyn Http>,
}

fn refused<T>(why: String) -> Result<T, LibraryError> {
    Err(LibraryError::Invalid(why))
}

impl FullText {
    pub fn new(library: Library, http: Arc<dyn Http>) -> FullText {
        FullText { library, http }
    }

    /// The note's first PDF as its property has it, whether or not the file is there.
    fn existing_pdf(&self, note: &VaultPath, p: &Properties) -> Option<String> {
        let is_pdf = |v: &String| {
            let file = self.library.resolve_link(v, note);
            file.is_some_and(|f| f.extension() == "pdf") || extension_of(unlink(v)) == "pdf"
        };
        self.library.attachment_values(p).into_iter().find(is_pdf)
    }

    fn identity(&self, p: &Properties) -> Identity {
        let field = |key| as_text(p.get(&self.library.prop(key)));
        let url = trim(&field(PropertyKey::Url)).to_string();
        Identity { doi: normalize_doi(&field(PropertyKey::Doi)), url: Some(url).filter(|url| !url.is_empty()) }
    }

    /// Looks for places to take a PDF from. `Invalid` says for the user why there is none.
    pub async fn search(&self, note: &VaultPath) -> Result<PdfOffer, LibraryError> {
        let (settings, name) = (self.library.settings(), note.stem());
        if !self.library.is_reference(note) {
            let why = tr("is not in the references folder:", "n'est pas dans le dossier des références :");
            return refused(format!("{name} {why} {}.", settings.references_folder));
        }
        let p = self.library.read_properties(note)?;
        if let Some(pdf) = self.existing_pdf(note, &p) {
            return refused(format!(
                "{name} {} ({pdf}). {} {} {}",
                tr("already has a PDF", "a déjà un PDF"),
                tr("Remove it from", "Retirez-le de"),
                settings.prop(PropertyKey::Attachments),
                tr("first to look for another.", "d'abord pour en chercher un autre.")
            ));
        }
        let identity = self.identity(&p);
        if identity == (Identity { doi: None, url: None }) {
            let why =
                tr("has no DOI or URL to look for a PDF with.", "n'a ni DOI ni adresse web pour chercher un PDF.");
            return refused(format!("{name} {why}"));
        }
        let (doi, email) = (identity.doi.as_deref(), &settings.crossref_mailto);
        let mut search = find_pdf_candidates(&*self.http, doi, identity.url.as_deref(), email).await;
        if doi.is_none() {
            let only_page = tr(
                "Without a DOI only the note's web page is checked: Unpaywall needs a DOI.",
                "Sans DOI, seule la page web de la note est consultée : il en faut un à Unpaywall.",
            );
            search.notes.insert(0, only_page.to_string());
        }
        if search.candidates.is_empty() {
            return refused(format!(
                "{} {name}. {} {}",
                tr("No PDF found for", "Aucun PDF trouvé pour"),
                search.notes.join(" "),
                tr("You can always attach your own copy.", "Vous pouvez toujours joindre votre propre copie.")
            ));
        }
        Ok(PdfOffer { note: note.clone(), search, identity })
    }

    /// Downloads the PDF chosen and attaches it. Nothing is saved when it is not a PDF, or when the note was
    /// changed to another source or got a PDF since the search. It gives the file's path.
    pub async fn save(&self, offer: &PdfOffer, chosen: &PdfCandidate) -> Result<VaultPath, LibraryError> {
        let (note, name) = (&offer.note, offer.note.stem());
        let bytes = download_pdf(&*self.http, &chosen.url).await.map_err(|why| {
            let failed = tr("Couldn't get a PDF from", "Aucun PDF obtenu de");
            let kept = tr("Nothing was saved.", "Rien n'a été enregistré.");
            LibraryError::Invalid(format!("{failed} {}: {why}. {kept}", describe_candidate(chosen)))
        })?;
        let library = self.library.exclusive().await?;
        let p = library.read_properties(note)?;
        let unsaved = tr("the download was not saved.", "le téléchargement n'a pas été enregistré.");
        if !library.is_reference(note) || self.identity(&p) != offer.identity {
            let why = tr("changed while the PDF downloaded;", "a changé pendant le téléchargement du PDF ;");
            return refused(format!("{name} {why} {unsaved}"));
        }
        if let Some(pdf) = self.existing_pdf(note, &p) {
            let (got, meanwhile) = (tr("got a PDF", "a reçu un PDF"), tr("meanwhile;", "entre-temps ;"));
            return refused(format!("{name} {got} ({pdf}) {meanwhile} {unsaved}"));
        }
        library.attach_new(note, &bytes, "pdf", &Naming::default())
    }
}
