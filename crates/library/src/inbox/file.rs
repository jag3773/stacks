use logic::path::VaultPath;

use super::{Inbox, Outcome, clip::fill_byline};
use crate::{
    automatic::Mode,
    citekey::family_from_full_name,
    formats::{FileInfo, InboxFormat, file_complete, identifiers_of, read_file},
    identifiers::{Identifier, IdentifierKind},
    js::re,
    library::{Exclusive, Filed, Naming, Sought},
    metadata::{
        dates::{parse_date, year_of},
        found::fill_texts,
        lookup::lookup,
        types::ReferenceData,
    },
    network::{NetworkTracker, looks_complete},
    pdf::PdfReadError,
    pdf_front::{PdfInfo, read_front},
    traits::LibraryError,
};

const MAX_IDENTIFIERS: usize = 3;
const PAGES: usize = 3;
const AT_REST_MS: u64 = 60_000;

impl Inbox {
    pub(super) async fn process_file(
        &self,
        file: &VaultPath,
        format: InboxFormat,
        mode: Mode,
    ) -> Result<Outcome, LibraryError> {
        let (library, settings) = (&self.library, self.library.settings());
        let bytes = library.vault().read_bytes(file)?;
        let whole = if format == InboxFormat::Pdf { looks_complete(&bytes) } else { file_complete(format, &bytes) };
        if !whole && (mode == Mode::Automatic || bytes.is_empty() || !self.is_at_rest(file)) {
            return Ok(Outcome::Incomplete);
        }
        let info = match self.read(format, &bytes) {
            Ok(info) => info,
            Err(why) => return Ok(Outcome::Unread(why)),
        };

        let net = NetworkTracker::new(&*self.http);
        let options = library.lookup_options();
        let (mut found, mut unanswered) = (None, None);
        for id in info.iter().flat_map(identifiers_of).take(MAX_IDENTIFIERS) {
            let asked = NetworkTracker::new(&net);
            found = lookup(&id, &asked, library.clock(), &options).await.data;
            if found.is_some() || net.unreachable() {
                break;
            }
            if asked.incomplete() {
                unanswered.get_or_insert(id);
            }
        }
        if found.is_none() && net.unreachable() {
            return Ok(Outcome::Offline);
        }
        let is_ebook = matches!(format, InboxFormat::Epub | InboxFormat::Mobi);
        let data = match found {
            Some(found) => fill_from_file(found, info.as_ref()),
            None => {
                let data = from_file(info.as_ref(), file.stem(), format.label(), is_ebook);
                match &unanswered {
                    Some(id) => with_identifier(data, id),
                    None => data,
                }
            }
        };

        let library = library.exclusive().await?;
        if !self.is_waiting(file, mode) {
            return Ok(Outcome::NotWaiting);
        }
        if library.vault().read_bytes(file)? != bytes {
            return Ok(Outcome::Changed);
        }
        match file_into(&library, file, &data, &settings.default_status) {
            Err(LibraryError::NotFound(gone)) if gone != *file && self.is_waiting(file, mode) => {
                file_into(&library, file, &data, &settings.default_status)
            }
            done => done,
        }
    }

    fn is_at_rest(&self, file: &VaultPath) -> bool {
        let written = self.library.vault().modified_ms(file);
        written.is_none_or(|ms| self.library.clock().now_ms().abs_diff(ms) >= AT_REST_MS)
    }

    fn read(&self, format: InboxFormat, bytes: &[u8]) -> Result<Option<FileInfo>, PdfReadError> {
        if format != InboxFormat::Pdf {
            return Ok(read_file(format, bytes).ok());
        }
        let pdf = PdfInfo::from(self.pdf.opening(bytes, PAGES)?);
        let front = read_front(&pdf.lines, pdf.creator.as_deref(), pdf.created.as_deref());
        let split = |line: String| -> Vec<String> {
            re!(r"\s*(?:;|,| and )\s*").split(&line).filter(|name| !name.is_empty()).map(String::from).collect()
        };
        Ok(Some(FileInfo {
            text: pdf.text,
            title: pdf.title,
            authors: pdf.author.map_or(front.authors, split),
            date: front.date,
            url: front.url,
            accessed: front.accessed,
            ..FileInfo::default()
        }))
    }
}

fn file_into(
    library: &Exclusive,
    file: &VaultPath,
    data: &ReferenceData,
    status: &str,
) -> Result<Outcome, LibraryError> {
    let mut known = library.find_existing_on_disk(&Sought::from(data), None)?;
    if known.is_none() {
        if let Some(same) = library.filed_copy(file, data)? {
            return Ok(Outcome::AlreadyFiled(same));
        }
        known = library.note_without_file(file, data, status)?;
    }
    let Some(note) = known else {
        let Filed { note, file } = library.create_with_file(data, status, file)?;
        return Ok(Outcome::Created { note, file, source: data.source.clone() });
    };
    let naming = Naming::from(data);
    if let Some(same) = library.already_filed(&note, file, &naming)? {
        return Ok(Outcome::AlreadyFiled(same));
    }
    let file = library.attach(&note, file, &naming)?;
    Ok(Outcome::Attached { note, file })
}

pub fn from_file(info: Option<&FileInfo>, fallback_title: &str, source: &str, is_book: bool) -> ReferenceData {
    let unread = FileInfo { book: is_book, ..FileInfo::default() };
    let info = info.unwrap_or(&unread);
    let id = |kind| info.identifiers.iter().find(|i| i.kind == kind).map(|i| i.value.clone());
    let date = info.date.as_deref().and_then(parse_date);
    let title = info.title.as_deref().filter(|t| !t.is_empty()).unwrap_or(fallback_title);
    ReferenceData {
        kind: if info.book { "book" } else { "document" }.to_string(),
        title: title.to_string(),
        family_names: info.authors.iter().map(|name| family_from_full_name(name)).collect(),
        authors: info.authors.clone(),
        year: date.as_deref().and_then(year_of),
        date,
        publisher: info.publisher.clone(),
        language: info.language.clone(),
        abstract_text: info.description.clone(),
        isbn: id(IdentifierKind::Isbn),
        doi: id(IdentifierKind::Doi),
        url: info.url.clone(),
        accessed: info.accessed.clone(),
        source: source.to_string(),
        ..ReferenceData::default()
    }
}

fn with_identifier(mut data: ReferenceData, id: &Identifier) -> ReferenceData {
    let place = match id.kind {
        IdentifierKind::Doi => &mut data.doi,
        IdentifierKind::Isbn => &mut data.isbn,
        IdentifierKind::Arxiv | IdentifierKind::Pmid | IdentifierKind::Url => &mut data.url,
    };
    place.get_or_insert_with(|| match id.kind {
        IdentifierKind::Arxiv => format!("https://arxiv.org/abs/{}", id.value),
        IdentifierKind::Pmid => format!("https://pubmed.ncbi.nlm.nih.gov/{}/", id.value),
        _ => id.value.clone(),
    });
    data
}

pub fn fill_from_file(mut found: ReferenceData, info: Option<&FileInfo>) -> ReferenceData {
    let Some(info) = info else { return found };
    let own = from_file(Some(info), "", "", false);
    fill_byline(&mut found, &own);
    fill_texts!(found, own, publisher language abstract_text url accessed);
    found
}
