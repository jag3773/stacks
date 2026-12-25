//! Finding the PDF of a source: where one may be, and whether what comes back is one. Only on request.
//!
//! Two places are asked: Unpaywall, by DOI, whose service requires an address to write to; and the page
//! of the work (its DOI's, or the note's URL), through its `citation_pdf_url` tag.

use std::fmt;

use logic::{lang::tr, net::is_nearby};
use serde_json::Value;
use url::Url;

use super::{
    html::Page,
    http::{
        SourceError, TIMEOUT_MS, decode_text, encode_component, field, header, is_success, items, parse_json, web_url,
    },
    webpage::{is_block_page, read_meta},
};
use crate::{
    js::{encode_uri, re, trim},
    traits::{Http, Request, Response},
};

/// How long the download of a PDF may take, which can be a whole book.
const DOWNLOAD_TIMEOUT_MS: u64 = 120_000;
const MAX_REDIRECTS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfSource {
    Unpaywall,
    LandingPage,
}

/// A place where the PDF may be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfCandidate {
    pub url: String,
    pub source: PdfSource,
    /// Unpaywall's `host_type`: "publisher" or "repository".
    pub host_type: Option<String>,
    /// Unpaywall's `version`: "publishedVersion", "acceptedVersion" or "submittedVersion".
    pub version: Option<String>,
    pub license: Option<String>,
    /// The name of the repository or site, when it is known.
    pub host: Option<String>,
}

/// "Unpaywall: repository, accepted manuscript, cc-by (europepmc.org)", for the user.
pub fn describe_candidate(c: &PdfCandidate) -> String {
    let host_type = c.host_type.as_deref().map(|t| match t {
        "publisher" => tr("publisher", "éditeur"),
        "repository" => tr("repository", "archive ouverte"),
        other => other,
    });
    let version = c.version.as_deref().map(|v| match v {
        "publishedVersion" => tr("published version", "version publiée"),
        "acceptedVersion" => tr("accepted manuscript", "manuscrit accepté"),
        "submittedVersion" => tr("submitted manuscript (preprint)", "manuscrit soumis (prépublication)"),
        other => other,
    });
    let mut out = match c.source {
        PdfSource::Unpaywall => "Unpaywall",
        PdfSource::LandingPage => tr("Landing page", "Page de l'article"),
    }
    .to_string();
    let details: Vec<&str> = [host_type, version, c.license.as_deref()].into_iter().flatten().collect();
    if !details.is_empty() {
        out += &format!("{}{}", tr(": ", " : "), details.join(", "));
    }
    let host = c.host.clone().or_else(|| Some(Url::parse(&c.url).ok()?.host_str()?.to_string()));
    host.map_or(out.clone(), |host| format!("{out} ({host})"))
}

/// An address on the web, in its normal form.
fn web(written: &str) -> Option<String> {
    web_url(trim(written)).map(String::from)
}

/// The address is this computer's, or one of its network.
fn leads_nearby(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.host_str().is_some_and(is_nearby))
}

/// The places an Unpaywall record gives, the best one first and none twice.
pub fn parse_unpaywall(record: &Value) -> Vec<PdfCandidate> {
    let mut out: Vec<PdfCandidate> = Vec::new();
    for place in record.get("best_oa_location").into_iter().chain(items(record, "oa_locations")).take(50) {
        let Some(url) = field(place, "url_for_pdf").and_then(web).filter(|url| !leads_nearby(url)) else { continue };
        if out.iter().any(|c| c.url == url) {
            continue;
        }
        let one = |key| field(place, key).map(String::from);
        out.push(PdfCandidate {
            url,
            source: PdfSource::Unpaywall,
            host_type: one("host_type"),
            version: one("version"),
            license: one("license"),
            host: one("repository_institution"),
        });
    }
    out
}

/// The PDF a page names in its `citation_pdf_url` tag. Only a whole address: after redirects, where the
/// page really is may not be known.
pub fn pdf_url_from_page(html: &str) -> Option<String> {
    read_meta(&Page::parse(html)).get("citation_pdf_url")?.iter().find_map(|url| web(url))
}

/// The file starts as a PDF: `%PDF-` in its first kilobyte, as readers allow.
pub fn has_pdf_magic(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

/// Why an answer is not a PDF, for the user; `None` when it is one.
pub fn not_pdf_reason(res: &Response) -> Option<String> {
    if !is_success(res.status) {
        return Some(SourceError::Status(res.status).to_string());
    }
    // Publishers send a sign-in page or a robot check in place of the PDF.
    let kind =
        trim(header(res, "content-type").unwrap_or_default().split(';').next().unwrap_or_default()).to_lowercase();
    let binary = re!(r"^(application/(pdf|x-pdf|octet-stream|force-download|download)|binary/octet-stream)$");
    if !kind.is_empty() && !binary.is_match(&kind) {
        let (sent, not_pdf) = (tr("the server sent", "le serveur a envoyé"), tr("not a PDF", "pas un PDF"));
        return Some(format!("{sent} {kind}, {not_pdf}"));
    }
    (!has_pdf_magic(&res.body)).then(|| tr("the file isn't a PDF", "le fichier n'est pas un PDF").to_string())
}

/// Why nothing was reached at the end of the redirects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowError {
    Http(SourceError),
    TooManyRedirects,
    /// A redirect to something that is not an address.
    InvalidRedirect,
    /// A redirect to a file, another program, or the local network.
    AwayFromWeb,
}

impl fmt::Display for FollowError {
    /// For the user, in the interface's language.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FollowError::Http(why) => return why.fmt(f),
            FollowError::TooManyRedirects => tr("too many redirects", "trop de redirections"),
            FollowError::InvalidRedirect => {
                tr("a redirect to an invalid address", "une redirection vers une adresse non valide")
            }
            FollowError::AwayFromWeb => tr("a redirect away from the web", "une redirection hors du web"),
        })
    }
}

/// Gets an address, and follows the redirects the network hands back, to the web only and five at most.
pub async fn follow(http: &dyn Http, url: &str, accept: &str, timeout_ms: u64) -> Result<Response, FollowError> {
    let mut current = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let headers = vec![("Accept".to_string(), accept.to_string())];
        let sent = http.send(Request { url: current.clone(), headers, timeout_ms }).await;
        let res = sent.map_err(|why| FollowError::Http(why.into()))?;
        let Some(location) = header(&res, "location").filter(|_| (300..400).contains(&res.status)) else {
            return Ok(res);
        };
        let next = Url::parse(&current).and_then(|base| base.join(location));
        let next = next.map_err(|_| FollowError::InvalidRedirect)?;
        let near = |url: &Url| url.host_str().is_some_and(is_nearby);
        if !matches!(next.scheme(), "https" | "http")
            || (near(&next) && !Url::parse(&current).is_ok_and(|at| near(&at)))
        {
            return Err(FollowError::AwayFromWeb);
        }
        current = next.into();
    }
    Err(FollowError::TooManyRedirects)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdfSearch {
    pub candidates: Vec<PdfCandidate>,
    /// What each place said when it had nothing, for the user.
    pub notes: Vec<String>,
}

/// Where a PDF of a work may be. Unpaywall is asked only with a DOI and an address to write to; the page
/// is the DOI's, or else the one of the note.
pub async fn find_pdf_candidates(http: &dyn Http, doi: Option<&str>, url: Option<&str>, email: &str) -> PdfSearch {
    let mut out = PdfSearch::default();
    let doi = doi.filter(|doi| !doi.is_empty());
    let email = trim(email);
    if let Some(doi) = doi {
        if email.is_empty() {
            let skipped = tr(
                "Unpaywall was skipped: it needs a contact email (Settings, Lookups).",
                "Unpaywall n'a pas été interrogé : il faut une adresse de contact (Réglages, Recherches).",
            );
            out.notes.push(skipped.to_string());
        } else {
            match ask_unpaywall(http, doi, email).await {
                Ok(found) => out.candidates = found,
                Err(note) => out.notes.push(note),
            }
        }
    }
    let landing = match doi {
        Some(doi) => Some(format!("https://doi.org/{}", encode_uri(doi))),
        // The address of the note is no better known than another: as for a lookup, only the web is asked.
        None => url.and_then(web).filter(|url| !leads_nearby(url)),
    };
    if let Some(landing) = landing {
        match ask_landing_page(http, &landing).await {
            Ok(url) if out.candidates.iter().any(|c| c.url == url) => {}
            Ok(url) => out.candidates.push(PdfCandidate {
                url,
                source: PdfSource::LandingPage,
                host_type: None,
                version: None,
                license: None,
                host: None,
            }),
            Err(note) => out.notes.push(note),
        }
    }
    out
}

/// The places Unpaywall knows, or what to tell the user when it knows none.
async fn ask_unpaywall(http: &dyn Http, doi: &str, email: &str) -> Result<Vec<PdfCandidate>, String> {
    let failed = |why: String| {
        format!("{} ({why}).", tr("Unpaywall couldn't be reached", "Unpaywall n'a pas pu être interrogé"))
    };
    let url = format!("https://api.unpaywall.org/v2/{}?email={}", encode_component(doi), encode_component(email));
    let headers = vec![("Accept".to_string(), "application/json".to_string())];
    let res = http.send(Request { url, headers, timeout_ms: TIMEOUT_MS }).await;
    let res = res.map_err(|why| failed(SourceError::Http(why).to_string()))?;
    if res.status == 404 {
        return Err(tr("Unpaywall doesn't know this DOI.", "Unpaywall ne connaît pas ce DOI.").to_string());
    }
    if !is_success(res.status) {
        return Err(format!("{} {}.", tr("Unpaywall answered", "Unpaywall a répondu"), res.status));
    }
    let record = parse_json(&decode_text(&res.body, header(&res, "content-type")));
    let found = parse_unpaywall(&record.ok_or_else(|| failed(SourceError::Malformed.to_string()))?);
    if found.is_empty() {
        let none = tr(
            "Unpaywall knows no open-access PDF for this DOI.",
            "Unpaywall ne connaît aucun PDF en libre accès pour ce DOI.",
        );
        return Err(none.to_string());
    }
    Ok(found)
}

/// The PDF the page of a work links, or what to tell the user when it links none.
async fn ask_landing_page(http: &dyn Http, url: &str) -> Result<String, String> {
    let res = follow(http, url, "text/html,application/xhtml+xml", TIMEOUT_MS).await.map_err(|why| {
        format!("{} ({why}).", tr("The landing page couldn't be read", "La page de l'article n'a pas pu être lue"))
    })?;
    if !is_success(res.status) {
        return Err(format!("{} {}.", tr("The landing page answered", "La page de l'article a répondu"), res.status));
    }
    let html = decode_text(&res.body, header(&res, "content-type"));
    // The page of a publisher has no file on this computer, nor on its network.
    let pdf = if is_block_page(&html) { None } else { pdf_url_from_page(&html).filter(|pdf| !leads_nearby(pdf)) };
    pdf.ok_or_else(|| tr("The landing page links no PDF.", "La page de l'article ne mène à aucun PDF.").to_string())
}

/// Downloads a PDF. The error says for the user why there is none.
pub async fn download_pdf(http: &dyn Http, url: &str) -> Result<Vec<u8>, String> {
    let res =
        follow(http, url, "application/pdf,*/*;q=0.5", DOWNLOAD_TIMEOUT_MS).await.map_err(|why| why.to_string())?;
    match not_pdf_reason(&res) {
        Some(why) => Err(why),
        None => Ok(res.body),
    }
}
