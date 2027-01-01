//! The library in the window: what its tests share, and one file for each part of it.

use std::time::Instant;

use super::*;
use host::Shelf;

mod auto;
mod citations;
pub mod cite;
mod dialogs;
mod documents;
mod hostile;
mod import;
mod import_outside;
mod jobs;
mod keyboard;
mod leaving;
mod lists;
mod messages;
mod narrow;
mod no_address;
mod pdfs;
mod settings;
mod size;
mod typing;
mod unasked;
mod undo;
mod upkeep;
// The host's own: a server on this computer that stands for the whole web.
#[allow(dead_code, reason = "each test program uses a part of it")]
#[path = "../../../../../../crates/host/tests/host/server.rs"]
pub mod server;
// PDFs made in memory, and the PDFium that reads them.
#[path = "../../../../../../crates/pdf/tests/common/mod.rs"]
pub mod made;

pub(super) type Cx = gpui::VisualTestContext;

/// The article every test looks up: DOI 10.5555/quiet.
pub(super) const WORK: &str = r#"{"message": {"type": "journal-article", "title": ["Quiet Harbours"], "DOI": "10.5555/quiet",
    "author": [{"given": "Ada", "family": "Quist"}], "issued": {"date-parts": [[2020, 5]]},
    "container-title": ["Journal of Tides"]}}"#;

/// A Crossref that knows that article, waits for ever about 10.5555/slow, and knows nothing else.
pub(super) fn crossref() -> server::Server {
    server::serve(|path| {
        // A DOI is the same in capitals.
        let path = path.to_lowercase();
        if path.starts_with("api.crossref.org/works/10.5555%2fquiet") {
            return server::json(WORK);
        }
        if path.contains("slow") { None } else { server::not_found() }
    })
}

/// The library asks `server` for everything from now on.
pub(super) fn ask(shell: &Entity<Shell>, server: &server::Server, cx: &mut Cx) {
    // The answers come from threads of their own.
    cx.executor().allow_parking();
    let network = server.network();
    shell.update(cx, |s, cx| {
        let index = s.indexing.index.clone().unwrap();
        s.library.shelf = Some(Arc::new(Shelf::with_network(index, network).unwrap()));
        cx.notify();
    });
    settle(cx);
}

/// Waits for what comes from a thread the test's clock does not know.
pub(super) fn until(what: &str, cx: &mut Cx, mut done: impl FnMut(&mut Cx) -> bool) {
    let start = Instant::now();
    loop {
        settle(cx);
        if done(cx) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A click on the element of that name.
pub(super) fn click(id: &'static str, cx: &mut Cx) {
    settle(cx);
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not drawn")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
}

pub(super) fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Runs a command by its words in the palette.
pub(super) fn command(words: &str, cx: &mut Cx) {
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input(&format!(">{words}"));
    cx.simulate_keystrokes("enter");
    settle(cx);
}

/// Waits for a message. A failure shows those there are.
pub(super) fn message(shell: &Entity<Shell>, tone: Tone, part: &str, cx: &mut Cx) {
    let start = Instant::now();
    loop {
        settle(cx);
        if shell.read_with(cx, |s, _| s.told(tone, part)) {
            return;
        }
        let said: Vec<_> = shell.read_with(cx, |s, _| s.toasts.iter().map(|toast| toast.text.clone()).collect());
        assert!(start.elapsed() < Duration::from_secs(20), "never said: {part}, but: {said:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The settings in use.
pub(super) fn set(shell: &Entity<Shell>, cx: &mut Cx) -> Arc<::library::settings::Settings> {
    shell.read_with(cx, |s, _| s.library.shelf.as_ref().unwrap().library.settings())
}

/// Lets `ms` pass, for the watcher of the vault and for what waits.
pub(super) fn pass(ms: u64, cx: &mut Cx) {
    watch(cx);
    cx.executor().advance_clock(Duration::from_millis(ms));
    settle(cx);
}

/// `until`, with time going on: for what the app does by itself. In small steps, so that no message is missed.
pub(super) fn by_itself(what: &str, cx: &mut Cx, mut done: impl FnMut(&mut Cx) -> bool) {
    until(what, cx, |cx| {
        cx.executor().advance_clock(Duration::from_millis(500));
        settle(cx);
        done(cx)
    });
}

/// Writes the settings as another program would, and lets the app see them.
pub(super) fn settings(root: &Path, json: &str, cx: &mut Cx) {
    write(root, ::library::settings::SETTINGS_PATH, json);
    watch(cx);
    settle(cx);
}

/// A page of the article of `WORK`, with a highlight on « quick brown » if `marked`.
pub(super) fn paper(marked: bool) -> Vec<u8> {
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

/// The `nth` button of a dialog, reached and pressed by the keys. The press ends when the key comes up, which a
/// simulated keystroke leaves out.
pub(super) fn press_button(nth: usize, cx: &mut Cx) {
    for _ in 0..nth {
        cx.simulate_keystrokes("tab");
    }
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
    settle(cx);
}
