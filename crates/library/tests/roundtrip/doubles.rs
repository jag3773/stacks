//! The tablet folder, the reader, the extraction and the user, in memory.

use std::{collections::BTreeMap, sync::Mutex};

use futures::{FutureExt, future::BoxFuture};
use library::{
    library::Library,
    pdf::{AnnotatedPage, AnnotatedPdf, Opening, PdfReadError, PdfReader, RawAnnotation},
    roundtrip::{ConflictChoice, ConflictInfo, Extraction, FileStat, RoundTripUi, TabletHost},
    traits::LibraryError,
};
use logic::path::VaultPath;

pub const TABLET: &str = "/tablet";

type Program = Box<dyn Fn(&FakeHost, &str) -> (Option<i32>, String) + Send + Sync>;
type During = Box<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub struct FakeHost {
    pub files: Mutex<BTreeMap<String, (Vec<u8>, u64)>>,
    /// A time that only goes forward.
    ticks: Mutex<u64>,
    /// A sync that never ends: every look sees another time.
    pub never_settles: bool,
    pub program: Option<Program>,
}

impl FakeHost {
    pub fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        self.write(&self.join(TABLET, name), bytes.as_ref());
    }

    pub fn write(&self, path: &str, bytes: &[u8]) {
        let mut ticks = self.ticks.lock().unwrap();
        *ticks += 1000;
        // After any time of the vault.
        let time = 4_000_000_000_000 + *ticks;
        self.files.lock().unwrap().insert(path.to_string(), (bytes.to_vec(), time));
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let files = self.files.lock().unwrap();
        files.get(&self.join(TABLET, name)).map(|(bytes, _)| String::from_utf8_lossy(bytes).into_owned())
    }
}

impl TabletHost for FakeHost {
    fn join(&self, dir: &str, name: &str) -> String {
        format!("{dir}/{name}")
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, LibraryError> {
        let files = self.files.lock().unwrap();
        files.get(path).map(|(bytes, _)| bytes.clone()).ok_or_else(|| LibraryError::Io(format!("no {path}")))
    }
    fn write_file(&self, path: &str, bytes: &[u8], replaces: Option<FileStat>) -> Result<bool, LibraryError> {
        if self.stat(path) != replaces {
            return Ok(false);
        }
        self.write(path, bytes);
        Ok(true)
    }
    fn stat(&self, path: &str) -> Option<FileStat> {
        let (size, mut mtime_ms) = self.files.lock().unwrap().get(path).map(|(b, time)| (b.len() as u64, *time))?;
        if self.never_settles {
            let mut ticks = self.ticks.lock().unwrap();
            *ticks += 1;
            mtime_ms += *ticks;
        }
        Some(FileStat { size, mtime_ms })
    }
    fn is_directory(&self, path: &str) -> bool {
        path == TABLET
    }
    fn list(&self, dir: &str) -> Result<Vec<String>, LibraryError> {
        let files = self.files.lock().unwrap();
        Ok(files.keys().filter_map(|p| p.strip_prefix(&format!("{dir}/"))).map(str::to_string).collect())
    }
    fn temp_dir(&self) -> Result<String, LibraryError> {
        Ok("/tmp".into())
    }
    fn remove_dir(&self, path: &str) {
        self.files.lock().unwrap().retain(|p, _| !p.starts_with(path));
    }
    fn run<'a>(&'a self, command: &'a str, _: u64) -> BoxFuture<'a, Result<(Option<i32>, String), LibraryError>> {
        let done = self.program.as_ref().map(|program| program(self, command));
        async move { done.ok_or_else(|| LibraryError::Io("no such program".into())) }.boxed()
    }
    fn quote(&self, path: &str) -> String {
        format!("'{path}'")
    }
    fn wait(&self, _: u64) -> BoxFuture<'_, ()> {
        async {}.boxed()
    }
}

/// The two paths of a command `'in' 'out'`.
pub fn paths_of(command: &str) -> (String, String) {
    let mut paths = command.split('\'').filter(|part| part.starts_with('/')).map(str::to_string);
    (paths.next().unwrap(), paths.next().unwrap())
}

pub struct FakeReader;

impl PdfReader for FakeReader {
    fn opening(&self, _: &[u8], _: usize) -> Result<Opening, PdfReadError> {
        Ok(Opening::default())
    }
    fn annotations(&self, pdf: &[u8]) -> Result<AnnotatedPdf, PdfReadError> {
        let text = String::from_utf8_lossy(pdf);
        if !text.contains("%%EOF") {
            return Err(PdfReadError::Unreadable("no end".into()));
        }
        let read = |(index, line): (usize, &str)| {
            let mut parts = line.splitn(3, ' ');
            let (subtype, y) = (parts.next()?.to_string(), parts.next()?.parse::<f64>().ok()?);
            let contents = parts.next().unwrap_or_default().to_string();
            Some(RawAnnotation { index, subtype, rect: [72., y, 300., y + 12.], contents, ..RawAnnotation::default() })
        };
        let annotations = text.lines().enumerate().filter_map(read).collect();
        let pages = vec![AnnotatedPage { number: 1, annotations, ..AnnotatedPage::default() }];
        Ok(AnnotatedPdf { page_count: 1 + text.matches("%page").count(), pages })
    }
}

/// Writes only the count of annotations in the note.
pub struct FakeExtraction {
    pub library: Library,
    pub fails: bool,
}

impl Extraction for FakeExtraction {
    fn extract<'a>(&'a self, note: &'a VaultPath, pdf: &'a [u8]) -> BoxFuture<'a, Result<String, LibraryError>> {
        async move {
            if self.fails {
                return Err(LibraryError::Io("no room".into()));
            }
            let count = FakeReader.annotations(pdf).map_or(0, |read| read.pages[0].annotations.len());
            let set = self.library.edit_properties(note, |p| {
                p.set("highlights", count.to_string().as_str().into());
                Ok(())
            });
            set?;
            Ok(format!("{count} annotations written to {}", note.stem()))
        }
        .boxed()
    }
}

#[derive(Default)]
pub struct FakeUi {
    pub notices: Mutex<Vec<String>>,
    pub conflicts: Mutex<Vec<ConflictInfo>>,
    pub choice: Mutex<Option<ConflictChoice>>,
    /// Runs while the question is open.
    pub while_open: Mutex<Option<During>>,
}

impl FakeUi {
    pub fn choose(&self, choice: ConflictChoice) {
        *self.choice.lock().unwrap() = Some(choice);
    }
    pub fn told(&self, what: &str) -> bool {
        self.notices.lock().unwrap().iter().any(|notice| notice.contains(what))
    }
    pub fn asked(&self) -> usize {
        self.conflicts.lock().unwrap().len()
    }
}

impl RoundTripUi for FakeUi {
    fn notice(&self, message: &str) {
        self.notices.lock().unwrap().push(message.to_string());
    }
    fn conflict(&self, info: ConflictInfo) -> BoxFuture<'_, ConflictChoice> {
        self.conflicts.lock().unwrap().push(info);
        if let Some(during) = &*self.while_open.lock().unwrap() {
            during();
        }
        let choice = self.choice.lock().unwrap().unwrap_or(ConflictChoice::Later);
        async move { choice }.boxed()
    }
}
