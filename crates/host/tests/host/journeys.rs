//! Whole journeys of a source, through the library as the app opens it.

use std::sync::Mutex;

use futures::{FutureExt, future::BoxFuture};
use library::{
    automatic::Mode,
    batch::BatchAction,
    duplicates::DuplicateGroup,
    file_import,
    identifiers::detect_identifier,
    inbox::Outcome,
    library::Added,
    maintenance,
    merge::{merge, plan_merge},
    roundtrip::{ConflictChoice, ConflictInfo, RoundTripUi},
    settings::{ImportChoices, SETTINGS_PATH},
    traits::LibraryError,
};
use server::{json, not_found, serve};

use super::*;

const WORK: &str = r#"{"message": {"type": "journal-article", "title": ["Quiet Harbours"], "DOI": "10.5555/quiet",
    "author": [{"given": "Ada", "family": "Quist"}], "issued": {"date-parts": [[2020, 5]]},
    "container-title": ["Journal of Tides"]}}"#;
const NOTE: &str = "References/quistQuietHarbours2020.md";
const PDF: &str = "References/attachments/quistQuietHarbours2020.pdf";

pub fn crossref() -> Server {
    serve(|path| match path.starts_with("api.crossref.org/works/10.5555%2Fquiet") {
        true => json(WORK),
        false => not_found(),
    })
}

/// A page of a paper, with its DOI, and a highlight if `marked`.
pub fn paper(marked: bool) -> Vec<u8> {
    let mark =
        made::Annot { quads: made::line_quad(96., 160., 650.), ..made::annot("Highlight", [96., 645., 160., 662.]) };
    let page = made::PageOf {
        text: vec![
            made::text(72., 700., "Quiet Harbours"),
            made::text(72., 675., "doi: 10.5555/quiet"),
            made::text(72., 650., "The quick brown fox jumps."),
        ],
        annots: if marked { vec![mark] } else { vec![] },
    };
    made::build_pdf(&[page], &made::Options::default())
}

#[test]
fn a_source_is_added_by_its_doi_once() {
    let (d, server) = (disk(&[("Drafts/a.md", "Mine.\n")]), crossref());
    let shelf = d.shelf(&server);
    let id = detect_identifier("https://doi.org/10.5555/quiet").unwrap();
    let found = block_on(shelf.look_up(&id));
    let data = found.data.unwrap();
    let add = || block_on(async { shelf.library.exclusive().await?.add(&data, "queued") });
    assert_eq!(add(), Ok(Added::New(path(NOTE))));
    let get = |key| d.prop(NOTE, key);
    assert_eq!(
        (get("doi"), get("title"), get("year")),
        ("10.5555/quiet".into(), "Quiet Harbours".into(), "2020".into())
    );
    assert_eq!((get("citekey"), get("status")), ("quistQuietHarbours2020".into(), "queued".into()));
    assert_eq!(add(), Ok(Added::Existing(path(NOTE))));
    assert_eq!(d.visible().len(), 2);
    assert_eq!(server.asked().len(), 1, "{:?}", server.asked());
    d.index_is_current();
}

/// A reference that a sync brought and the index has not seen is found on the disk.
#[test]
fn a_source_already_there_is_found_before_the_index_knows_it() {
    let (d, server) = (disk(&[]), crossref());
    let shelf = d.shelf(&server);
    put(&d.root, "References/theirs.md", "---\ndoi: 10.5555/QUIET\n---\n");
    let data = block_on(shelf.look_up(&detect_identifier("10.5555/quiet").unwrap())).data.unwrap();
    let added = block_on(async { shelf.library.exclusive().await?.add(&data, "queued") });
    assert_eq!(added, Ok(Added::Existing(path("References/theirs.md"))));
}

#[test]
fn a_pdf_of_the_inbox_becomes_a_reference() {
    if !made::pdfium() {
        return;
    }
    let (d, server) = (disk(&[]), crossref());
    put(&d.root, "Inbox/download (3).pdf", paper(false));
    let shelf = d.shelf(&server);
    let done = block_on(shelf.inbox.process(&path("Inbox/download (3).pdf"), Mode::Asked)).unwrap();
    let Outcome::Created { note, file, .. } = done else { panic!("{done:?}") };
    assert_eq!((note.as_str(), file.as_str()), (NOTE, PDF));
    assert_eq!(d.prop(NOTE, "title"), "Quiet Harbours");
    assert_eq!(d.visible().into_keys().collect::<Vec<_>>(), [PDF, NOTE]);
    assert_eq!(fs::read(d.root.join(PDF)).unwrap(), paper(false));
    assert_eq!(shelf.library.pdf_of(&note), Some(file));
    d.index_is_current();
}

#[test]
fn the_annotations_of_a_real_pdf_go_into_the_note() {
    if !made::pdfium() {
        return;
    }
    let name = "mimic-macos-preview-yellow";
    let d = disk(&[("References/a.md", &format!("---\nattachments: [\"[[{name}.pdf]]\"]\n---\nMine.\n"))]);
    put(&d.root, &format!("References/attachments/{name}.pdf"), made::fixture(&format!("{name}.pdf")));
    d.index.catch_up().unwrap();
    let shelf = d.shelf(&server::empty());
    let done = shelf.extract(&path("References/a.md")).unwrap();
    assert!(done.changed && done.count > 0);
    let expected = String::from_utf8(made::fixture(&format!("{name}.expected.md"))).unwrap();
    let text = d.text("References/a.md");
    assert!(text.contains(expected.trim()) && text.contains("\nMine.\n"), "{text}");
    assert!(!shelf.extract(&path("References/a.md")).unwrap().changed);
    assert_eq!(d.text("References/a.md"), text);
}

#[test]
fn an_import_then_its_undo_give_back_every_byte() {
    let mine = "\u{feff}---\r\ndoi: 10.1000/abc   # by hand\r\ntags: [a]\r\n---\r\nMine.  \r\n";
    let bib = include_str!("../../../library/tests/fixtures/importers/library.csl.json");
    let d = disk(&[("References/old name.md", mine), ("Drafts/b.md", "See [[old name]].\n"), ("library.json", bib)]);
    let shelf = d.shelf(&server::empty());
    let before = d.visible();
    let choices =
        ImportChoices { export_path: "library.json".into(), rename_to_current_keys: true, ..Default::default() };
    let preview = file_import::plan(&shelf.library, &choices).unwrap();
    assert_eq!(d.visible(), before, "a preview writes nothing");
    let mut steps = Vec::new();
    let done = block_on(shelf.import(&preview.plan, &choices, &mut |n, of| steps.push((n, of)), &|| false)).unwrap();
    assert!(steps.len() > 1 && steps.last().is_some_and(|(n, of)| n == of), "{steps:?}");
    assert_eq!(d.prop("References/doe2020.md", "title"), "A Study of Things");
    assert_eq!(d.text("Drafts/b.md"), "See [[doe2020]].\n");
    assert!(!d.root.join("References/old name.md").exists());
    d.index_is_current();

    let undone = block_on(shelf.undo_import()).unwrap();
    assert!(undone.skipped.is_empty(), "{undone:?}");
    let mut after = d.visible();
    assert!(after.remove(done.report.as_str()).is_some(), "the report stays");
    assert_eq!(after, before);
    d.index_is_current();
    assert!(matches!(block_on(shelf.undo_import()), Err(LibraryError::Invalid(_))), "nothing more to undo");
}

#[test]
fn a_merge_points_every_link_to_the_note_kept() {
    let d = disk(&[
        ("References/smith2020.md", "---\ncitekey: smith2020\ndoi: 10.1000/x\n---\n# T\n"),
        (
            "References/smith2020a.md",
            "---\ncitekey: smith2020a\ndoi: 10.1000/X\npublisher: P\n---\n# T\n\nOnly here.\n",
        ),
        ("Drafts/essay.md", "As [[smith2020a|Smith]] says. `[[smith2020a]]` stays.\r\n"),
    ]);
    let shelf = d.shelf(&server::empty());
    let groups: Vec<DuplicateGroup> = maintenance::duplicate_groups(&shelf.library).unwrap();
    let [keep, drop] = &groups[0].paths[..] else { panic!("{groups:?}") };
    let plan = plan_merge(&shelf.library, keep, drop).unwrap();
    let done = block_on(async { merge(&shelf.library.exclusive().await.unwrap(), &[plan]) });
    assert_eq!((done.merged, done.stopped), (1, None));
    assert_eq!(d.text("Drafts/essay.md"), "As [[smith2020|Smith]] says. `[[smith2020a]]` stays.\r\n");
    assert_eq!(d.prop("References/smith2020.md", "publisher"), "P");
    assert!(d.text("References/smith2020.md").contains("Only here."));
    assert!(d.names().contains(&".trash/smith2020a.md".to_string()), "{:?}", d.names());
    d.index_is_current();
}

#[derive(Default)]
pub struct Ui(Mutex<Vec<String>>);

impl RoundTripUi for Ui {
    fn notice(&self, message: &str) {
        self.0.lock().unwrap().push(message.into());
    }
    fn conflict(&self, _: ConflictInfo) -> BoxFuture<'_, ConflictChoice> {
        async { ConflictChoice::Later }.boxed()
    }
}

#[test]
fn a_pdf_goes_to_the_tablet_and_comes_back_with_its_highlights() {
    if !made::pdfium() {
        return;
    }
    let note = "---\nattachments: [\"[[a b.pdf]]\"]\nstatus: queued\n---\nMine.\n";
    let (d, tablet) = (disk(&[("References/a.md", note)]), TempDir::new("tablet-trip"));
    put(&d.root, "References/attachments/a b.pdf", paper(false));
    d.index.catch_up().unwrap();
    let shelf = d.shelf(&server::empty());
    // A command of the user's, run on a copy of what comes back.
    let command = if cfg!(windows) { "copy {in} {out}" } else { "cp {in} {out} && echo done" };
    block_on(async {
        shelf.library.exclusive().await?.change_settings(|s| {
            s.tablet_folder = tablet.to_str().unwrap().into();
            s.pre_extraction_command = command.into();
        })
    })
    .unwrap();
    let ui = Ui::default();
    let trip = shelf.round_trip(&ui);
    block_on(trip.send(&path("References/a.md"))).unwrap();
    assert_eq!(fs::read(tablet.join("a b.pdf")).unwrap(), paper(false));
    // The tablet's reader saves it.
    fs::write(tablet.join("a b.pdf"), paper(true)).unwrap();
    assert_eq!(block_on(trip.check_all(true)), Ok(1), "{:?}", ui.0.lock().unwrap());
    assert_eq!(fs::read(d.root.join("References/attachments/a b.pdf")).unwrap(), paper(true));
    let text = d.text("References/a.md");
    assert!(text.contains("quick brown") && text.contains("\nMine.\n"), "{text}");
    assert_eq!(block_on(trip.check_all(true)), Ok(0), "nothing new");
    assert_eq!(d.text("References/a.md"), text);
    d.index_is_current();
}

#[test]
fn settings_changed_on_the_disk_are_taken_in() {
    let d = disk(&[]);
    let shelf = d.shelf(&server::empty());
    let changed = || block_on(shelf.settings_changed());
    assert_eq!(changed(), Ok(false), "there is no file yet");
    put(&d.root, SETTINGS_PATH, r#"{"referencesFolder": "Sources"}"#);
    assert_eq!(changed(), Ok(true));
    assert_eq!(shelf.library.settings().references_folder, "Sources");
    assert_eq!(changed(), Ok(false));
    for broken in ["<<<<<<< ours\n{", "[]"] {
        put(&d.root, SETTINGS_PATH, broken);
        assert!(matches!(changed(), Err(LibraryError::Invalid(_))));
        assert_eq!(shelf.library.settings().references_folder, "Sources", "those in use stay");
        assert_eq!(d.text(SETTINGS_PATH), broken);
    }
}

#[test]
fn the_automations_are_off_beside_the_plugin_only() {
    let automations = |d: &Disk| d.shelf(&server::empty()).library.settings().app.automations;
    assert!(automations(&disk(&[])));
    let plugin = r#"{"referencesFolder": "Sources"}"#;
    let d = disk(&[(".obsidian/plugins/stacks/data.json", plugin)]);
    assert!(!automations(&d));
    assert_eq!(d.shelf(&server::empty()).library.settings().references_folder, "Sources");
    assert_eq!(d.text(".obsidian/plugins/stacks/data.json"), plugin);
}

#[test]
fn a_batch_completes_a_note_by_its_doi() {
    let (d, server) = (disk(&[("References/a.md", "---\ndoi: 10.5555/quiet\n---\n")]), crossref());
    let shelf = d.shelf(&server);
    let kindle = |note: &VaultPath| shelf.complete(note);
    let batch = shelf.batch(&kindle);
    let plan = batch.plan(batch.all_references().unwrap().files, &BatchAction::Complete);
    assert_eq!(plan.items.len(), 1);
    assert_eq!(block_on(batch.apply(&plan.items[0].item, &BatchAction::Complete)), Ok(true));
    assert!(d.visible().into_values().any(|text| String::from_utf8_lossy(&text).contains("title: Quiet Harbours")));
}

/// `Shelf::open` makes an index of its own, and ends what a killed program left.
#[test]
fn a_vault_opens_by_its_folder() {
    let (root, home) = (TempDir::new("open"), TempDir::new("open-home"));
    put(&root, "References/a.md", "---\ndoi: 10.1/x\n---\n");
    assert!(Shelf::open(&home.join("nowhere")).is_err());
    let shelf = Shelf::open(&root).unwrap();
    assert_eq!(shelf.library.reference_files(), Ok(vec![path("References/a.md")]));
    let index = shelf.index().read(|index| index.file().parent().unwrap().to_path_buf());
    drop(shelf);
    // It is in the user's own cache folder: the test leaves nothing there.
    fs::remove_dir_all(index).unwrap();
}

/// The app has notes open while the library gives them another name: it asks where they went.
#[test]
fn the_files_the_library_renames_are_told_once_in_order() {
    let (d, server) = (disk(&[("References/one.md", "[[two]]\n"), ("References/two.md", "Two.\n")]), crossref());
    let shelf = d.shelf(&server);
    let vault = shelf.library.vault();
    assert_eq!(shelf.moves(), []);
    vault.rename_and_relink(&path("References/two.md"), &path("References/three.md")).unwrap();
    vault.rename(&path("References/three.md"), &path("Drafts/four.md")).unwrap();
    assert!(vault.rename(&path("References/gone.md"), &path("References/x.md")).is_err());
    let moves = [
        (path("References/two.md"), path("References/three.md")),
        (path("References/three.md"), path("Drafts/four.md")),
    ];
    assert_eq!((shelf.moves(), shelf.take_moves()), (moves.to_vec(), moves.to_vec()));
    assert_eq!(shelf.moves(), []);
}

/// Open Library gives an ISBN for a title and its author; the book is then looked up as any other.
#[test]
fn a_book_is_looked_up_by_its_title_and_author() {
    let server = serve(|path| match path {
        p if p.starts_with("openlibrary.org/search.json") => {
            json(r#"{"docs": [{"title": "Quiet Harbours", "author_name": ["Ada Quist"], "isbn": ["9780306406157"]}]}"#)
        }
        _ => not_found(),
    });
    let d = disk(&[]);
    block_on(d.shelf(&server).look_up_book("Quiet Harbours", "Ada Quist"));
    let asked = server.asked();
    assert!(asked[0].contains("search.json?title=Quiet+Harbours&author=Quist"), "{asked:?}");
    assert!(asked.iter().skip(1).any(|url| url.contains("9780306406157")), "{asked:?}");
}
