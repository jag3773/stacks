//! The actions of a batch on the notes of a vault: which notes a scope covers, what an action would do to
//! each, and doing it to one. What an action changes in properties, and running a batch, are in `batch`.

use futures::future::BoxFuture;
use logic::{lang::tr, path::VaultPath};

use crate::{
    batch::{
        BatchAction, BatchPlan, BatchProperties, apply_to_properties, link_target, linked_from, linking_to, plan_batch,
        property_skip_reason, same_link_target,
    },
    js::trim,
    kindle::kindle_book,
    library::{Completion, Library},
    links::find_links,
    metadata::lookup::{LookupOptions, lookup},
    network::NetworkTracker,
    properties::PropertyKey::{Collections, Status, Title},
    text::as_text,
    traits::{Http, LibraryError},
};

/// Some notes, and what they are, always shown in the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchScope {
    pub label: String,
    pub files: Vec<VaultPath>,
}

/// Completes a note of the Kindle Highlights plugin: looks its book up by title and author when it has no
/// identifier, and gives its highlights to the reference already in the library. It says whether it changed
/// something.
pub type CompleteKindle<'a> = dyn Fn(&VaultPath) -> BoxFuture<'a, Result<bool, LibraryError>> + Send + Sync + 'a;

pub struct BatchActions<'a> {
    library: &'a Library,
    http: &'a dyn Http,
    kindle: Option<&'a CompleteKindle<'a>>,
}

/// The files the links of some notes lead to, as pairs, from their text and their properties. A note that is
/// not UTF-8 is read as well as it can be: it must not hide the links of all the others.
fn links_of(library: &Library, notes: &[VaultPath]) -> Result<Vec<(VaultPath, VaultPath)>, LibraryError> {
    let mut out = Vec::new();
    for note in notes {
        let found = find_links(&String::from_utf8_lossy(&library.vault().read_bytes(note)?));
        let targets = found.iter().filter(|l| !l.target.is_empty());
        out.extend(targets.filter_map(|l| Some((note.clone(), library.links().resolve(&l.target, note)?))));
    }
    Ok(out)
}

impl<'a> BatchActions<'a> {
    pub fn new(library: &'a Library, http: &'a dyn Http) -> BatchActions<'a> {
        BatchActions { library, http, kindle: None }
    }

    /// The same, with what completes the notes of the Kindle plugin. Without it they are completed as any
    /// other note.
    pub fn with_kindle(self, complete: &'a CompleteKindle<'a>) -> BatchActions<'a> {
        BatchActions { kindle: Some(complete), ..self }
    }

    pub fn all_references(&self) -> Result<BatchScope, LibraryError> {
        let label = tr("All references in", "Toutes les références de");
        let label = format!("{label} {}", self.library.settings().references_folder);
        Ok(BatchScope { label, files: self.library.reference_files()? })
    }

    /// The references of a folder, however deep.
    pub fn in_folder(&self, folder: &VaultPath) -> Result<BatchScope, LibraryError> {
        let mut files = self.library.reference_files()?;
        files.retain(|f| f.is_in(folder));
        Ok(BatchScope { label: format!("{} {folder}", tr("References in", "Références de")), files })
    }

    /// The references a note links to.
    pub fn linked_from(&self, note: &VaultPath) -> Result<BatchScope, LibraryError> {
        let mut files = linked_from(&links_of(self.library, std::slice::from_ref(note))?, note);
        files.retain(|f| self.library.is_reference(f));
        let label = tr("References linked from", "Références citées par");
        Ok(BatchScope { label: format!("{label} {}", note.stem()), files })
    }

    /// The references that link to a note, such as the members of a collection.
    pub fn linking_to(&self, note: &VaultPath) -> Result<BatchScope, LibraryError> {
        let files = linking_to(&links_of(self.library, &self.library.reference_files()?)?, note);
        let label = tr("References linking to", "Références ayant un lien vers");
        Ok(BatchScope { label: format!("{label} {}", note.stem()), files })
    }

    /// What an action would do to each file. It only reads.
    pub fn plan(&self, files: Vec<VaultPath>, action: &BatchAction) -> BatchPlan<VaultPath> {
        plan_batch(files, |file| self.skip_reason(file, action))
    }

    /// Why an action would leave a file as it is; `None` when it would not.
    pub fn skip_reason(&self, file: &VaultPath, action: &BatchAction) -> Option<String> {
        let (library, settings) = (self.library, self.library.settings());
        if !library.is_reference(file) {
            return Some(tr("not in the references folder", "pas dans le dossier des références").to_string());
        }
        let p = library.properties(file);
        match action {
            BatchAction::Complete => {
                let named = library.identifier_of(file).is_some()
                    || self.is_kindle(file)
                    || !trim(&as_text(p.get(settings.prop(Title)))).is_empty();
                (!named).then(|| tr("no ISBN, DOI, URL or title", "ni ISBN, ni DOI, ni URL, ni titre").to_string())
            }
            action => property_skip_reason(&p, action, &names(&settings), &|a, b| self.same(a, b, file)),
        }
    }

    /// Two links of a note are the same collection when they lead to one note, or else when they name it.
    fn same(&self, a: &str, b: &str, note: &VaultPath) -> bool {
        let to = |link: &str| {
            let target = link_target(link);
            if target.is_empty() { None } else { self.library.links().resolve(&target, note) }
        };
        match (to(a), to(b)) {
            (Some(a), Some(b)) => a == b,
            _ => same_link_target(a, b),
        }
    }

    /// A Kindle note that something here can complete.
    fn is_kindle(&self, file: &VaultPath) -> bool {
        self.kindle.is_some() && kindle_book(self.library.properties(file).as_slice()).is_some()
    }

    /// Does an action to one file; it says whether that changed it. The reasons of the preview are asked
    /// again: a note can change while a long batch runs.
    pub async fn apply(&self, file: &VaultPath, action: &BatchAction) -> Result<bool, LibraryError> {
        let library = self.library;
        library.assert_active()?;
        if !library.vault().exists(file) {
            return Err(LibraryError::NotFound(file.clone()));
        }
        if self.skip_reason(file, action).is_some() {
            return Ok(false);
        }
        match action {
            BatchAction::RegenerateCitekey => {
                let library = library.exclusive().await?;
                let before = library.citekey_of(file);
                let named = library.regenerate_citekey(file)?;
                Ok(named.citekey != before || named.path != *file)
            }
            BatchAction::Complete => self.complete(file).await,
            action => {
                let settings = library.settings();
                library.edit_properties(file, |p| {
                    apply_to_properties(p, action, &names(&settings), &|a, b| self.same(a, b, file));
                    Ok(())
                })
            }
        }
    }

    /// Fills and names a note from its identifier, or from its own properties when it has none.
    async fn complete(&self, file: &VaultPath) -> Result<bool, LibraryError> {
        let (library, settings) = (self.library, self.library.settings());
        if let Some(complete) = self.kindle.filter(|_| self.is_kindle(file)) {
            return complete(file).await;
        }
        let status = Some(settings.default_status.as_str());
        let Some(id) = library.identifier_of(file) else {
            library.exclusive().await?.complete(file, &Completion { status, ..Completion::default() })?;
            return Ok(true);
        };
        let net = NetworkTracker::new(self.http);
        let mailto = Some(trim(&settings.crossref_mailto).to_string()).filter(|m| !m.is_empty());
        let options = LookupOptions { crossref_mailto: mailto, ..LookupOptions::default() };
        let Some(data) = lookup(&id, &net, library.clock(), &options).await.data else {
            let why = if net.unreachable() {
                tr("couldn't reach the network", "le réseau est injoignable").to_string()
            } else {
                format!("{} {}", tr("nothing found for", "rien trouvé pour"), id.value)
            };
            return Err(LibraryError::Invalid(why));
        };
        let library = library.exclusive().await?;
        if !library.vault().exists(file) {
            return Err(LibraryError::NotFound(file.clone()));
        }
        // What was found is of the identifier the note had.
        if library.identifier_of(file).as_ref() != Some(&id) {
            let why = tr("changed during lookup", "modifiée pendant la recherche");
            return Err(LibraryError::Invalid(why.to_string()));
        }
        library.complete(file, &Completion { data: Some(&data), status, ..Completion::default() })?;
        Ok(true)
    }
}

fn names(settings: &crate::settings::Settings) -> BatchProperties<'_> {
    BatchProperties { status: settings.prop(Status), collections: settings.prop(Collections) }
}
