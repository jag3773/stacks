//! The reading round trip, against a vault, a tablet folder and PDFs in memory. Ported from the plugin's
//! `roundtrip.test.ts`, then what must hold when something fails or changes at the wrong moment.

#[path = "../common/mod.rs"]
mod common;
#[path = "../imports/crashing.rs"]
mod crashing;

mod conflicts;
mod doubles;
mod failures;
mod returns;
mod unsure;

use std::sync::Arc;

use common::*;
use crashing::Crashing;
use doubles::*;
use futures::lock::Mutex;
use library::{
    library::{Library, VaultLinks},
    roundtrip::{ConflictChoice, ReturnState, RoundTrip, classify_return, sha256},
    settings::{SentRecord, Settings},
    traits::{LibraryError, VaultAccess},
};
use logic::{front::get_property, lang::in_english};

const NOTE: &str = "References/smith2020.md";
const PDF: &str = "References/attachments/smith2020.pdf";
const NAME: &str = "smith2020.pdf";
const NOTE_TEXT: &str =
    "---\ncitekey: smith2020\nstatus: reading\npdf: \"[[smith2020.pdf]]\"\n---\n# Smith\n\nMy own thoughts.\n";

/// PDFs as `FakeReader` reads them: a line for each annotation, with its height on the page and its comment.
const CLEAN: &str = "%PDF-1.7\n%%EOF";
const HIGHLIGHTED: &str = "%PDF-1.7\nHighlight 700 Key point\nHighlight 600\n%%EOF";
const ONE: &str = "%PDF-1.7\nUnderline 600\n%%EOF";
const VAULT_EDIT: &str = "%PDF-1.7\nStrikeOut 700\n%%EOF";

struct Setup {
    vault: Arc<Crashing>,
    library: Library,
    clock: Arc<FixedClock>,
    host: FakeHost,
    ui: FakeUi,
    extraction: FakeExtraction,
    turn: Mutex<()>,
}

fn setup() -> Setup {
    setup_with(|_| {})
}

fn setup_with(edit: impl Fn(&mut Settings)) -> Setup {
    let vault = Arc::new(Crashing::new(MemoryVault::with(&[(NOTE, NOTE_TEXT), (PDF, CLEAN)])));
    let mut settings = Settings { tablet_folder: TABLET.into(), ..Settings::default() };
    edit(&mut settings);
    settings.save(&vault.disk).unwrap();
    open(vault, settings, FakeHost::default())
}

/// The program at a start: the settings, the vault and the tablet folder it finds.
fn open(vault: Arc<Crashing>, settings: Settings, host: FakeHost) -> Setup {
    let clock = Arc::new(FixedClock::at(2026, 1, 31));
    let links = Arc::new(VaultLinks::new(vault.clone()));
    let library = Library::new(vault.clone(), links, clock.clone(), settings);
    let extraction = FakeExtraction { library: library.clone(), fails: false };
    Setup { vault, library, clock, host, ui: FakeUi::default(), extraction, turn: Mutex::new(()) }
}

impl Setup {
    fn round_trip(&self) -> RoundTrip<'_> {
        RoundTrip::new(&self.library, &self.host, &FakeReader, &self.extraction, &self.ui, &self.turn)
    }

    fn send(&self) -> Result<String, LibraryError> {
        in_english(|| run(self.round_trip().send(&path(NOTE))))
    }

    fn check(&self) -> Result<usize, LibraryError> {
        in_english(|| run(self.round_trip().check_all(false)))
    }

    fn renamed(&self, from: &str, to: &str) {
        run(self.round_trip().on_vault_rename(&path(from), &path(to))).unwrap();
    }

    /// The tablet saves its copy, clearly after the last sync.
    fn tablet(&self, pdf: &str) {
        self.clock.advance(5000);
        self.host.put(NAME, pdf);
    }

    fn text(&self, p: &str) -> String {
        self.vault.disk.text(p).unwrap_or_else(|| panic!("no {p} in {:?}", self.vault.disk.paths()))
    }

    fn prop(&self, key: &str) -> String {
        get_property(&self.text(NOTE), key).map(|v| v.text()).unwrap_or_default()
    }

    fn record(&self) -> SentRecord {
        self.library.settings().tablet_sent[NAME].clone()
    }

    /// The copies kept beside the PDF.
    fn copies(&self) -> Vec<String> {
        self.vault.disk.paths().into_iter().filter(|p| p.contains("copy")).collect()
    }
}

#[test]
fn a_returned_copy_is_classified() {
    let rec = SentRecord { vault_hash: "v".into(), external_hash: "e".into(), ..SentRecord::default() };
    assert_eq!(classify_return(&rec, "e", "v"), ReturnState::Unchanged);
    assert_eq!(classify_return(&rec, "e2", "v"), ReturnState::Returned);
    assert_eq!(classify_return(&rec, "e2", "v2"), ReturnState::Conflict);
    assert_eq!(classify_return(&rec, "same", "same"), ReturnState::Unchanged, "both changed to the same content");
}

/// The app runs it on its background threads.
#[test]
fn the_work_can_go_to_another_thread() {
    fn sendable<T: Send>(_: &T) {}
    let (s, note) = (setup(), path(NOTE));
    let round_trip = s.round_trip();
    sendable(&round_trip.send(&note));
    sendable(&round_trip.check_all(true));
    sendable(&round_trip.check_one(NAME));
}
