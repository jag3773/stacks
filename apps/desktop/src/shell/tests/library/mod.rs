//! The library in the window: what its tests share, and one file for each part of it.

use std::time::Instant;

use super::*;
use host::Shelf;

mod dialogs;
mod jobs;
mod lists;
mod settings;
// The host's own: a server on this computer that stands for the whole web.
#[allow(dead_code, reason = "each test program uses a part of it")]
#[path = "../../../../../../crates/host/tests/host/server.rs"]
pub mod server;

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

/// The settings in use.
pub(super) fn set(shell: &Entity<Shell>, cx: &mut Cx) -> Arc<::library::settings::Settings> {
    shell.read_with(cx, |s, _| s.library.shelf.as_ref().unwrap().library.settings())
}
