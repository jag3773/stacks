//! The program `killed` starts and kills.

use std::path::PathBuf;

use futures::{FutureExt, future::BoxFuture, lock::Mutex};
use host::{Computer, Pdfium};
use library::{
    automatic::Mode,
    extract::extract,
    file_import,
    maintenance::{apply_repair, check, duplicate_groups},
    merge::{merge, plan_merge},
    roundtrip::{Extraction, FileStat, RoundTrip, TabletHost},
    settings::ImportChoices,
    traits::LibraryError,
};

use super::{
    journeys::{Ui, crossref},
    killed::JOB,
    *,
};

/// The computer, but for the waits.
struct Quick(Computer);

impl TabletHost for Quick {
    fn join(&self, dir: &str, name: &str) -> String {
        self.0.join(dir, name)
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, LibraryError> {
        self.0.read_file(path)
    }
    fn write_file(&self, path: &str, bytes: &[u8], replaces: Option<FileStat>) -> Result<bool, LibraryError> {
        self.0.write_file(path, bytes, replaces)
    }
    fn stat(&self, path: &str) -> Option<FileStat> {
        self.0.stat(path)
    }
    fn is_directory(&self, path: &str) -> bool {
        self.0.is_directory(path)
    }
    fn list(&self, dir: &str) -> Result<Vec<String>, LibraryError> {
        self.0.list(dir)
    }
    fn temp_dir(&self) -> Result<String, LibraryError> {
        self.0.temp_dir()
    }
    fn remove_dir(&self, path: &str) {
        self.0.remove_dir(path);
    }
    fn run<'a>(&'a self, command: &'a str, ms: u64) -> BoxFuture<'a, Result<(Option<i32>, String), LibraryError>> {
        self.0.run(command, ms)
    }
    fn quote(&self, path: &str) -> String {
        self.0.quote(path)
    }
    fn wait(&self, _: u64) -> BoxFuture<'_, ()> {
        self.0.wait(5)
    }
}

struct Extract<'a>(&'a Shelf);

impl Extraction for Extract<'_> {
    fn extract<'a>(&'a self, note: &'a VaultPath, pdf: &'a [u8]) -> BoxFuture<'a, Result<String, LibraryError>> {
        async move { extract(&self.0.library, &Pdfium, note, Some(pdf)).map(|done| format!("{done:?}")) }.boxed()
    }
}

/// The program, as it is started each time.
#[test]
fn the_child() {
    let Ok(job) = std::env::var(JOB) else { return };
    let [job, root, cache, _tablet] = &job.split('|').collect::<Vec<_>>()[..] else { panic!("{job}") };
    let index = VaultIndex::open_in(Path::new(root), Path::new(cache)).unwrap();
    index.catch_up().unwrap();
    let server = crossref();
    let shelf = Shelf::with_network(Arc::new(index), server.network()).unwrap();
    if matches!(*job, "inbox" | "trip") {
        made::pdfium();
    }
    println!("\nready");
    match *job {
        "import" => {
            let choices = ImportChoices {
                export_path: "library.json".into(),
                rename_to_current_keys: true,
                ..Default::default()
            };
            let plan = file_import::plan(&shelf.library, &choices).unwrap().plan;
            let done = block_on(shelf.import(&plan, &choices, &mut |_, _| (), &|| false)).unwrap();
            assert!(done.left.is_empty(), "{:?}", done.left);
        }
        "undo" => {
            // Killed before the backup was announced, the import had changed nothing.
            if !shelf.library.settings().last_import_backup.is_empty() {
                let undone = block_on(shelf.undo_import()).unwrap();
                assert!(undone.skipped.is_empty(), "{undone:?}");
            }
        }
        "merge" => {
            for group in duplicate_groups(&shelf.library).unwrap() {
                let plan = plan_merge(&shelf.library, &group.paths[0], &group.paths[1]).unwrap();
                let done = block_on(async { merge(&shelf.library.exclusive().await.unwrap(), &[plan]) });
                assert_eq!(done.stopped, None);
            }
        }
        "inbox" => {
            let mut failed = Vec::new();
            let each = |file: &VaultPath, done: &Result<_, LibraryError>| {
                failed.extend(done.as_ref().err().map(|e| format!("{file}: {e}")));
            };
            block_on(shelf.inbox.process_all(Mode::Asked, each)).unwrap();
            assert!(failed.is_empty(), "{failed:?}");
            for repair in check(&shelf.library).unwrap().repairs {
                block_on(async { apply_repair(&shelf.library.exclusive().await?, &repair) }).unwrap();
            }
        }
        "send" => {
            let (ui, note) = (Ui::default(), path("References/a.md"));
            block_on(shelf.round_trip(&ui).send(&note)).unwrap();
        }
        "trip" => {
            let (ui, turn, extract) = (Ui::default(), Mutex::new(()), Extract(&shelf));
            let host = Quick(Computer::new(&PathBuf::from(root)));
            let trip = RoundTrip::new(&shelf.library, &host, &Pdfium, &extract, &ui, &turn);
            block_on(trip.check_all(false)).unwrap();
        }
        other => panic!("{other}"),
    }
}
