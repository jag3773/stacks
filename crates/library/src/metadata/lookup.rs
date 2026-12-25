//! Looking a source up: which services are asked for each kind of identifier, in which order, and how
//! their answers complete each other.

use futures::future::{BoxFuture, FutureExt, ready};
use logic::{lang::tr, net::is_nearby};

use super::{
    arxiv::lookup_arxiv,
    crossref::{lookup_crossref, lookup_doi_org},
    found::{fill_people, fill_texts},
    github::lookup_github,
    googlebooks::lookup_google_books,
    http::SourceError,
    openlibrary::{lookup_open_library, search_open_library},
    pubmed::lookup_pubmed,
    types::ReferenceData,
    webpage::lookup_webpage,
};
use crate::{
    citekey::family_from_full_name,
    identifiers::{Identifier, IdentifierKind, pubmed_id_from_url},
    js::trim,
    traits::{Clock, Http, HttpError, Request, Response},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupOptions {
    /// The address Crossref may write to, from the settings.
    pub crossref_mailto: Option<String>,
    /// How long the whole lookup may take, all its requests together.
    pub timeout_ms: u64,
}

impl Default for LookupOptions {
    fn default() -> Self {
        LookupOptions { crossref_mailto: None, timeout_ms: 45_000 }
    }
}

/// A service that was asked and did not do its part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFailure {
    /// Its name, to show.
    pub source: &'static str,
    pub why: SourceError,
}

/// What a lookup gave. Data and failures come together when one service failed and another answered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LookupResult {
    pub data: Option<ReferenceData>,
    pub failed: Vec<SourceFailure>,
}

/// Asks the services that know this kind of identifier.
pub async fn lookup(id: &Identifier, http: &dyn Http, clock: &dyn Clock, options: &LookupOptions) -> LookupResult {
    let http = Bounded::new(http, clock, options);
    let mut asked = Asked { http: &http, mailto: options.crossref_mailto.as_deref(), failed: Vec::new() };
    let data = match id.kind {
        IdentifierKind::Isbn => asked.isbn(&id.value).await,
        IdentifierKind::Doi => asked.doi(&id.value).await,
        IdentifierKind::Arxiv => {
            let found = lookup_arxiv(&http, &id.value).await;
            asked.note("arXiv", found)
        }
        IdentifierKind::Pmid => asked.pmid(&id.value).await,
        // A web page changes: citing it takes the day it was read. A work found through its DOI is the
        // published version, and does not.
        IdentifierKind::Url => asked.url(&id.value).await.map(|mut data| {
            if data.doi.is_none() {
                data.accessed.get_or_insert_with(|| clock.today().to_string());
            }
            data
        }),
    };
    LookupResult { data, failed: asked.failed }
}

/// A book by its title and first author, for when nothing gives its ISBN: a store's page that was a robot
/// check, a clipping without the number. Open Library's search must leave no doubt about the book; its
/// ISBN is then looked up.
pub async fn lookup_book_by_title(
    title: &str,
    authors: &[String],
    http: &dyn Http,
    clock: &dyn Clock,
    options: &LookupOptions,
) -> LookupResult {
    let family = authors.first().map(|a| family_from_full_name(a)).unwrap_or_default();
    if trim(title).is_empty() || family.is_empty() {
        return LookupResult::default();
    }
    let http = Bounded::new(http, clock, options);
    let mut asked = Asked { http: &http, mailto: options.crossref_mailto.as_deref(), failed: Vec::new() };
    let found = search_open_library(&http, title, &family).await;
    let data = match asked.note("Open Library", found) {
        Some(isbn) => asked.isbn(&isbn).await,
        None => None,
    };
    LookupResult { data, failed: asked.failed }
}

/// `page`, with each empty field taken from `more`.
pub fn fill_gaps(mut page: ReferenceData, more: &ReferenceData) -> ReferenceData {
    if page.authors.is_empty() && !more.authors.is_empty() {
        page.family_names.clone_from(&more.family_names);
    }
    if page.date.is_none() && more.date.is_some() {
        page.year = more.year;
    }
    page.year = page.year.or(more.year);
    fill_people!(page, more, authors editors translators contributors);
    fill_texts!(page, more, date publisher abstract_text place edition series language volume issue pages issn journal);
    page
}

/// A network that gives up when the time of the whole lookup is over.
struct Bounded<'a> {
    http: &'a dyn Http,
    clock: &'a dyn Clock,
    until_ms: u64,
}

impl<'a> Bounded<'a> {
    fn new(http: &'a dyn Http, clock: &'a dyn Clock, options: &LookupOptions) -> Bounded<'a> {
        Bounded { http, clock, until_ms: clock.now_ms().saturating_add(options.timeout_ms) }
    }
}

impl Http for Bounded<'_> {
    fn send(&self, mut req: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        let left = self.until_ms.saturating_sub(self.clock.now_ms());
        if left == 0 {
            return ready(Err(HttpError::Timeout)).boxed();
        }
        req.timeout_ms = req.timeout_ms.min(left);
        self.http.send(req)
    }
}

/// The services asked for one source, and those that failed.
struct Asked<'a> {
    http: &'a dyn Http,
    mailto: Option<&'a str>,
    failed: Vec<SourceFailure>,
}

impl Asked<'_> {
    /// The answer of a service; its failure is kept, and the lookup goes on without it.
    fn note<T>(&mut self, source: &'static str, answer: Result<Option<T>, SourceError>) -> Option<T> {
        answer.unwrap_or_else(|why| {
            self.failed.push(SourceFailure { source, why });
            None
        })
    }

    async fn google_books(&mut self, isbn: &str) -> Option<ReferenceData> {
        let found = lookup_google_books(self.http, isbn).await;
        self.note("Google Books", found)
    }

    /// Open Library first. Its records are often bare (no description, sometimes no author or date), and
    /// Google Books then gives what they lack.
    async fn isbn(&mut self, isbn: &str) -> Option<ReferenceData> {
        let found = lookup_open_library(self.http, isbn).await;
        let Some(book) = self.note("Open Library", found) else { return self.google_books(isbn).await };
        let is_whole = book.abstract_text.is_some() && is_known(&book);
        let more = if is_whole { None } else { self.google_books(isbn).await };
        Some(match more {
            Some(more) => fill_gaps(book, &more),
            None => book,
        })
    }

    async fn doi(&mut self, doi: &str) -> Option<ReferenceData> {
        let found = lookup_crossref(self.http, doi, self.mailto).await;
        if let Some(work) = self.note("Crossref", found) {
            return Some(work);
        }
        let found = lookup_doi_org(self.http, doi).await;
        self.note("doi.org", found)
    }

    /// PubMed's summary has no abstract and only initials: when it names a DOI, Crossref's record leads and
    /// PubMed fills it.
    async fn pmid(&mut self, pmid: &str) -> Option<ReferenceData> {
        let found = lookup_pubmed(self.http, pmid).await;
        let rec = self.note("PubMed", found)?;
        let Some(doi) = &rec.doi else { return Some(rec) };
        let Some(work) = self.doi(doi).await else { return Some(rec) };
        let mut whole = fill_gaps(work, &rec);
        whole.url = whole.url.or(rec.url);
        whole.pmid = Some(pmid.to_string());
        whole.source = format!("{} {} PubMed", whole.source, tr("and", "et"));
        Some(whole)
    }

    async fn url(&mut self, url: &str) -> Option<ReferenceData> {
        // A note may come from anywhere: its address must not have this app ask a router or another program here.
        if url::Url::parse(url).is_ok_and(|url| url.host_str().is_some_and(is_nearby)) {
            let why = tr("this address is not one of the web", "cette adresse n'est pas sur le web");
            let why = SourceError::Http(HttpError::Other(why.into()));
            self.failed.push(SourceFailure { source: tr("web page", "page web"), why });
            return None;
        }
        let found = lookup_github(self.http, url).await;
        if let Some(repo) = self.note("GitHub", found) {
            return Some(repo);
        }
        // PubMed's record is cleaner than its page, which may be a cookie check.
        if let Some(pmid) = pubmed_id_from_url(url) {
            return self.pmid(&pmid).await;
        }
        let found = lookup_webpage(self.http, url).await;
        let page = self.note(tr("web page", "page web"), found)?;
        if let Some(doi) = &page.doi
            && let Some(mut work) = self.doi(doi).await
        {
            work.url = work.url.or(page.url);
            return Some(work);
        }
        if let Some(pmid) = &page.pmid
            && let Some(mut rec) = self.pmid(pmid).await
        {
            rec.url = page.url.or(rec.url);
            return Some(rec);
        }
        // The page of a book, in a store, often lacks what the catalogues have. Its own values win.
        if let Some(isbn) = &page.isbn
            && (page.abstract_text.is_none() || !is_known(&page))
            && let Some(book) = self.isbn(isbn).await
        {
            return Some(fill_gaps(page, &book));
        }
        Some(page)
    }
}

/// Its author, date and publisher are there.
fn is_known(book: &ReferenceData) -> bool {
    !book.authors.is_empty() && book.date.is_some() && book.publisher.is_some()
}
