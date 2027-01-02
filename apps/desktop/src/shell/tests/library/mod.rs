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
#[path = "../../../../../../crates/pdf/tests/common/mod.rs"]
pub mod made;
mod messages;
mod narrow;
mod no_address;
mod pdfs;
#[allow(dead_code, reason = "each test program uses a part of it")]
#[path = "../../../../../../crates/host/tests/host/server.rs"]
pub mod server;
mod settings;
mod size;
mod typing;
mod unasked;
mod undo;
mod upkeep;

pub(super) type Cx = gpui::VisualTestContext;

pub(super) const WORK: &str = r#"{"message": {"type": "journal-article", "title": ["Quiet Harbours"], "DOI": "10.5555/quiet",
    "author": [{"given": "Ada", "family": "Quist"}], "issued": {"date-parts": [[2020, 5]]},
    "container-title": ["Journal of Tides"]}}"#;

pub(super) fn crossref() -> server::Server {
    server::serve(|path| {
        let path = path.to_lowercase();
        if path.starts_with("api.crossref.org/works/10.5555%2fquiet") {
            return server::json(WORK);
        }
        if path.contains("slow") { None } else { server::not_found() }
    })
}

pub(super) fn ask(shell: &Entity<Shell>, server: &server::Server, cx: &mut Cx) {
    cx.executor().allow_parking();
    let network = server.network();
    shell.update(cx, |s, cx| {
        let index = s.indexing.index.clone().unwrap();
        s.library.shelf = Some(Arc::new(Shelf::with_network(index, network).unwrap()));
        cx.notify();
    });
    settle(cx);
}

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

pub(super) fn command(words: &str, cx: &mut Cx) {
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input(&format!(">{words}"));
    cx.simulate_keystrokes("enter");
    settle(cx);
}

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

pub(super) fn set(shell: &Entity<Shell>, cx: &mut Cx) -> Arc<::library::settings::Settings> {
    shell.read_with(cx, |s, _| s.library.shelf.as_ref().unwrap().library.settings())
}

pub(super) fn pass(ms: u64, cx: &mut Cx) {
    watch(cx);
    cx.executor().advance_clock(Duration::from_millis(ms));
    settle(cx);
}

pub(super) fn by_itself(what: &str, cx: &mut Cx, mut done: impl FnMut(&mut Cx) -> bool) {
    until(what, cx, |cx| {
        cx.executor().advance_clock(Duration::from_millis(500));
        settle(cx);
        done(cx)
    });
}

pub(super) fn settings(root: &Path, json: &str, cx: &mut Cx) {
    write(root, ::library::settings::SETTINGS_PATH, json);
    watch(cx);
    settle(cx);
}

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

pub(super) fn press_button(nth: usize, cx: &mut Cx) {
    for _ in 0..nth {
        cx.simulate_keystrokes("tab");
    }
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
    settle(cx);
}
