//! What waits to become a reference: files and clips of the inbox, notes given an identifier, and a PDF
//! looked for on request. Ported from the plugin's `inbox-formats`, `fulltext`, `sync`, `scholarly`,
//! `pdffront`, `kindle` and `vault` tests.

#[path = "../common/mod.rs"]
mod common;
#[path = "../vault/hooked.rs"]
mod hooked;

mod arriving;
mod attacks;
mod clip_values;
mod clips;
mod duplicates;
mod files;
mod find_pdf;
mod killed;
mod kindle;
mod notes;
mod outcomes;
mod printed;
mod same_names;
mod settling;
mod web_pages;

use std::sync::{Arc, Mutex};

use common::*;
use futures::future::BoxFuture;
use hooked::Hooked;
use library::{
    automatic::Mode,
    completion::Completer,
    fulltext::FullText,
    inbox::{Inbox, Outcome},
    library::{Library, VaultLinks},
    pdf::{AnnotatedPdf, Opening, PdfReadError, PdfReader, TextItem},
    settings::Settings,
    traits::{Http, HttpError, LibraryError, Request, Response},
};
use logic::{front::get_property, path::VaultPath};

/// A network whose answers can change during a test.
struct Net(Mutex<Arc<FakeHttp>>);

impl Http for Net {
    fn send(&self, req: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        let now = self.0.lock().unwrap().clone();
        Box::pin(async move { now.send(req).await })
    }
}

/// A reader that finds this text in every PDF, or cannot read any.
struct FakePdf(Option<&'static str>);

impl PdfReader for FakePdf {
    fn opening(&self, _: &[u8], _: usize) -> Result<Opening, PdfReadError> {
        let text = self.0.ok_or(PdfReadError::Encrypted)?;
        let item = TextItem { text: text.to_string(), ends_line: true, ..TextItem::default() };
        Ok(Opening { pages: vec![vec![item]], ..Opening::default() })
    }

    fn annotations(&self, _: &[u8]) -> Result<AnnotatedPdf, PdfReadError> {
        Ok(AnnotatedPdf::default())
    }
}

struct Setup {
    vault: Arc<Hooked>,
    clock: Arc<FixedClock>,
    library: Library,
    net: Arc<Net>,
    inbox: Inbox,
    completer: Completer,
    full_text: FullText,
}

fn setup_with(files: &[(&str, &str)], pdf: Arc<dyn PdfReader>, change: impl FnOnce(&mut Settings)) -> Setup {
    let mut settings = Settings::default();
    change(&mut settings);
    let vault = Arc::new(Hooked::new(MemoryVault::with(files)));
    let clock = Arc::new(FixedClock::at(2026, 1, 31));
    let links = Arc::new(VaultLinks::new(vault.clone()));
    let library = Library::new(vault.clone(), links, clock.clone(), settings);
    let net = Arc::new(Net(Mutex::new(Arc::new(FakeHttp::routes(Vec::new())))));
    Setup {
        inbox: Inbox::new(library.clone(), net.clone(), pdf),
        completer: Completer::new(library.clone(), net.clone()),
        full_text: FullText::new(library.clone(), net.clone()),
        vault,
        clock,
        library,
        net,
    }
}

/// A vault with these files, PDFs that hold no text, and a network that knows nothing.
fn with(files: &[(&str, &str)]) -> Setup {
    setup_with(files, Arc::new(FakePdf(Some(""))), |_| {})
}

/// The same, whose PDFs all hold this text.
fn with_pdfs(files: &[(&str, &str)], text: &'static str) -> Setup {
    setup_with(files, Arc::new(FakePdf(Some(text))), |_| {})
}

impl Setup {
    /// From now on the network answers so.
    fn answer(&self, handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) {
        *self.net.0.lock().unwrap() = Arc::new(FakeHttp::new(handler));
    }

    fn offline(&self) {
        self.answer(|_| Reply::offline());
    }

    /// The addresses asked since the last `answer`.
    fn urls(&self) -> Vec<String> {
        self.net.0.lock().unwrap().urls()
    }

    fn process(&self, file: &str, mode: Mode) -> Result<Outcome, LibraryError> {
        run(self.inbox.process(&path(file), mode))
    }

    fn automatic(&self, file: &str) -> Outcome {
        self.process(file, Mode::Automatic).unwrap()
    }

    /// Processes a file that must be filed, and gives its note.
    fn filed(&self, file: &str) -> String {
        let done = self.automatic(file);
        done.note().unwrap_or_else(|| panic!("{done:?}")).to_string()
    }

    fn text(&self, p: &str) -> String {
        self.vault.disk.text(p).unwrap_or_else(|| panic!("no {p} in {:?}", self.paths()))
    }

    /// A property of a note as text; empty when it has none.
    fn prop(&self, p: &str, key: &str) -> String {
        get_property(&self.text(p), key).map(|v| v.text()).unwrap_or_default()
    }

    fn list(&self, p: &str, key: &str) -> Vec<String> {
        get_property(&self.text(p), key).map(|v| v.items()).unwrap_or_default()
    }

    fn paths(&self) -> Vec<String> {
        self.vault.disk.paths()
    }

    fn has(&self, p: &str) -> bool {
        self.paths().iter().any(|q| q == p)
    }

    /// The reference notes there are.
    fn references(&self) -> Vec<String> {
        self.library.reference_files().unwrap().iter().map(VaultPath::to_string).collect()
    }
}

/// Crossref knows one work, by Ada Lovelace in 1843.
fn crossref(doi: &'static str, title: &'static str) -> impl Fn(&Request) -> Reply + Send + Sync + 'static {
    let asked = doi.replace('/', "%2F");
    move |req| {
        if !req.url.contains(&asked) {
            return Reply::status(404);
        }
        let work = serde_json::json!({ "message": {
            "type": "journal-article", "title": [title], "DOI": doi,
            "author": [{ "given": "Ada", "family": "Lovelace" }],
            "issued": { "date-parts": [[1843]] },
        }});
        Reply::json(&work.to_string())
    }
}

/// Every address gives this web page.
fn page(html: &'static str) -> impl Fn(&Request) -> Reply + Send + Sync + 'static {
    move |_| Reply::html(html)
}

/// The whole of a small PDF, told apart by its text.
fn pdf_file(text: &str) -> String {
    format!("%PDF-1.7 {text}\nstartxref\n0\n%%EOF\n")
}
