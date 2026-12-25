//! The library's tools on a real vault, with a server on this computer for the whole web.

#[path = "../../../../host/tests/host/server.rs"]
mod server;

use std::{fs, path::Path, sync::Arc};

use host::VaultIndex;
use logic::lang::in_english;
use platform::scratch::TempDir;
use serde_json::{Value, json};
use server::{json as answer, not_found, serve};

use super::Shelved;
use crate::{Server, tools, vault::Vault};

const WORK: &str = r#"{"message": {"type": "journal-article", "title": ["Quiet Harbours"], "DOI": "10.5555/quiet",
    "author": [{"given": "Ada", "family": "Quist"}], "issued": {"date-parts": [[2020, 5]]},
    "container-title": ["Journal of Tides"]}}"#;
const NOTE: &str = "References/quistQuietHarbours2020.md";
const TIDES: &str = "---\ntitle: Tides at Night\nauthors: [Bo Marsh, Ada Quist]\nyear: 2011\ntype: book\n\
    publisher: Low Water\ncitekey: marsh2011\ndoi: 10.5555/TIDES\n---\n";

/// A server whose lookups go to `web`, as if the first library tool had just been called.
fn over(root: &Path, cache: &Path, web: &server::Server, read_only: bool) -> Server {
    let index = Arc::new(VaultIndex::open_in(root, cache).unwrap());
    let shelf = Shelved::open(index, Some(web.network()), read_only).unwrap();
    let vault = Some(Vault::open(root.to_path_buf()).unwrap());
    Server { vault, blind: String::new(), read_only, shelf: Some(shelf) }
}

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Every file of the vault, hidden ones included.
fn files(dir: &Path) -> Vec<String> {
    let mut all = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        match entry.path().is_dir() {
            true => all.extend(files(&entry.path())),
            false => all.push(format!("{} {}", entry.path().display(), fs::read_to_string(entry.path()).unwrap())),
        }
    }
    all.sort();
    all
}

#[track_caller]
fn ok(server: &mut Server, tool: &str, args: Value) -> Value {
    let done = in_english(|| tools::call(server, tool, &args));
    assert!(!done.is_error, "{}", done.structured);
    done.structured
}

#[track_caller]
fn err(server: &mut Server, tool: &str, args: Value) -> String {
    let done = in_english(|| tools::call(server, tool, &args));
    assert!(done.is_error, "{}", done.structured);
    done.structured["error"].as_str().unwrap().to_string()
}

fn crossref() -> server::Server {
    serve(|path| match path.starts_with("api.crossref.org/works/10.5555%2Fquiet") {
        true => answer(WORK),
        false => not_found(),
    })
}

#[test]
fn a_source_is_added_once() {
    let (root, cache, web) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"), crossref());
    let mut server = over(&root, &cache, &web, false);
    let made = ok(&mut server, "library_add", json!({"identifier": "https://doi.org/10.5555/quiet"}));
    assert_eq!(
        made,
        json!({
            "path": NOTE, "citekey": "quistQuietHarbours2020", "title": "Quiet Harbours", "authors": "Ada Quist",
            "year": "2020", "already_there": false, "source": "Crossref", "failed": [],
        })
    );
    let text = fs::read_to_string(root.join(NOTE)).unwrap();
    assert!(text.contains("doi: 10.5555/quiet") && text.contains("status: queued"), "{text}");
    // The other tools see it at once.
    assert_eq!(ok(&mut server, "read_note", json!({"note": "quistQuietHarbours2020"}))["path"], NOTE);

    let asked = web.asked().len();
    let again = ok(&mut server, "library_add", json!({"identifier": "doi:10.5555/QUIET"}));
    assert_eq!((&again["already_there"], &again["path"]), (&json!(true), &json!(NOTE)));
    assert_eq!(web.asked().len(), asked, "a source that is there is not looked up");
    assert_eq!(fs::read_to_string(root.join(NOTE)).unwrap(), text);
    assert_eq!(files(&root).len(), 1);
}

/// A page names the work the library has under its DOI: only the lookup can tell.
#[test]
fn a_source_the_lookup_recognises_is_not_added_twice() {
    let page = r#"<html><head><title>Quiet</title><meta name="citation_title" content="Quiet Harbours">
        <meta name="citation_doi" content="10.5555/quiet"></head><body>Text</body></html>"#;
    let web = serve(move |path| match path {
        "example.org/quiet" => Some((200, "text/html", page.into())),
        path if path.starts_with("api.crossref.org/works/10.5555%2Fquiet") => answer(WORK),
        _ => not_found(),
    });
    let (root, cache) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"));
    put(&root, "References/mine.md", "---\ndoi: 10.5555/quiet\n---\nMine.\n");
    let mut server = over(&root, &cache, &web, false);
    let before = files(&root);
    let found = ok(&mut server, "library_add", json!({"identifier": "https://example.org/quiet"}));
    assert_eq!((&found["already_there"], &found["path"]), (&json!(true), &json!("References/mine.md")));
    assert_eq!(found["citekey"], Value::Null, "the note has none yet");
    assert_eq!(files(&root), before);
}

#[test]
fn a_service_that_fails_is_named_and_nothing_is_written() {
    let web = serve(|path| match path {
        path if path.starts_with("api.crossref.org") => Some((503, "text/plain", "later".into())),
        path if path.starts_with("openlibrary.org") => Some((500, "text/plain", "no".into())),
        path if path.starts_with("www.googleapis.com") => answer(
            r#"{"items": [{"volumeInfo": {"title": "Low Water", "authors": ["Bo Marsh"], "publishedDate": "2011",
                "industryIdentifiers": [{"type": "ISBN_13", "identifier": "9780306406157"}]}}]}"#,
        ),
        _ => not_found(),
    });
    let (root, cache) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"));
    let mut server = over(&root, &cache, &web, false);
    let why = err(&mut server, "library_add", json!({"identifier": "10.5555/quiet"}));
    assert!(why.contains("10.5555/quiet") && why.contains("Crossref (") && why.contains("503"), "{why}");
    assert!(why.contains("nothing was written"), "{why}");
    assert!(files(&root).is_empty());
    // Another service had it: the note is made, and the failure told.
    let made = ok(&mut server, "library_add", json!({"identifier": "978-0-306-40615-7"}));
    assert_eq!((&made["title"], &made["already_there"]), (&json!("Low Water"), &json!(false)));
    assert_eq!(made["failed"][0]["service"], "Open Library", "{made}");
    assert!(made["failed"][0]["reason"].as_str().unwrap().contains("500"), "{made}");
}

#[test]
fn what_is_no_source_is_refused_before_any_request() {
    let (root, cache, web) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"), server::empty());
    let mut server = over(&root, &cache, &web, false);
    assert_eq!(err(&mut server, "library_add", json!({})), "`identifier` is missing");
    assert!(err(&mut server, "library_add", json!({"identifier": "a quiet book"})).contains("is not a DOI"));
    // An agent may repeat what a note told it: it never asks this computer or its network.
    for near in ["http://127.0.0.1:631/", "http://2130706433/", "http://[::1]/", "http://nas.local/", "192.168.1.1/x"] {
        let why = err(&mut server, "library_add", json!({"identifier": near}));
        assert!(why.contains("not on the web"), "{near}: {why}");
    }
    assert!(web.asked().is_empty(), "{:?}", web.asked());
    let unknown = err(&mut server, "library_add", json!({"identifier": "10.5555/unknown"}));
    assert_eq!(unknown, "nothing found for `10.5555/unknown`; nothing was written");
    assert!(files(&root).is_empty());
}

#[test]
fn sources_are_found_best_first() {
    let (root, cache, web) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"), server::empty());
    put(&root, "References/marsh2011.md", TIDES);
    put(&root, "References/ebb.md", "---\ntitle: On Marsh Tides\nauthors: [Cy Reed]\ncitekey: reed1999\n---\n");
    put(&root, "Notes/marsh.md", "# marsh\n");
    let mut server = over(&root, &cache, &web, false);
    let keys = |found: &Value| -> Vec<String> {
        found["hits"].as_array().unwrap().iter().map(|h| h["citekey"].as_str().unwrap().to_string()).collect()
    };
    let found = ok(&mut server, "library_find", json!({"query": "marsh"}));
    assert_eq!((keys(&found), &found["total"]), (vec!["marsh2011".into(), "reed1999".into()], &json!(2)));
    assert_eq!(
        found["hits"][0],
        json!({
            "citekey": "marsh2011", "title": "Tides at Night", "authors": "Bo Marsh, Ada Quist", "year": "2011",
            "path": "References/marsh2011.md",
        })
    );
    let one = ok(&mut server, "library_find", json!({"query": "marsh", "limit": 1}));
    assert_eq!((keys(&one), &one["total"]), (vec!["marsh2011".into()], &json!(2)));
    assert_eq!(ok(&mut server, "library_find", json!({"query": "nothing"}))["total"], 0);
    // Written by another program since the library was opened.
    put(&root, "References/late.md", "---\ntitle: Late\ncitekey: late2024\n---\n");
    assert_eq!(keys(&ok(&mut server, "library_find", json!({"query": "late"}))), ["late2024"]);
    put(&root, "References/late.md", "---\ntitle: Later still\ncitekey: later2025\n---\n");
    assert_eq!(keys(&ok(&mut server, "library_find", json!({"query": "late"}))), ["later2025"]);
}

#[test]
fn sources_are_cited_in_a_style() {
    let (root, cache, web) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"), server::empty());
    put(&root, "References/marsh2011.md", TIDES);
    put(&root, "References/reed.md", "---\ntitle: Ebb\nauthors: [Cy Reed]\nyear: 1999\ncitekey: reed1999\n---\n");
    let mut server = over(&root, &cache, &web, false);
    let cited = ok(&mut server, "library_cite", json!({"citekeys": ["marsh2011", "@reed1999", "nobody"]}));
    let text = cited["text"].as_str().unwrap();
    assert!(text.starts_with('(') && text.contains("Marsh and Quist 2011") && text.contains("Reed 1999"), "{text}");
    assert_eq!((&cited["missing"], &cited["form"]), (&json!(["nobody"]), &json!("citation")));
    let list = ok(&mut server, "library_cite", json!({"citekeys": ["reed1999", "marsh2011"], "form": "bibliography"}));
    let text = list["text"].as_str().unwrap();
    assert!(text.contains("Tides at Night") && text.lines().count() == 2, "{text}");
    assert!(list["markdown"].as_str().unwrap().contains("*Tides at Night*"), "{list}");
    let said = ok(&mut server, "library_cite", json!({"citekeys": ["marsh2011"], "form": "in_text"}));
    assert_eq!(said["text"], "Marsh and Quist (2011)");

    let style = r#"<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0"><info><title>Bare</title>
        <id>bare</id></info><citation><layout prefix="{" suffix="}"><text variable="title"/></layout></citation></style>"#;
    put(&root, "Styles/bare.csl", style);
    let bare = ok(&mut server, "library_cite", json!({"citekeys": ["marsh2011"], "style": "Styles/bare.csl"}));
    assert_eq!((&bare["text"], &bare["style"]), (&json!("{Tides at Night}"), &json!("Bare")));

    let mut why = |args: Value| err(&mut server, "library_cite", args);
    assert_eq!(why(json!({"citekeys": []})), "`citekeys` must be a list of citekeys");
    assert_eq!(why(json!({"citekeys": "marsh2011"})), "`citekeys` must be a list of citekeys");
    assert!(why(json!({"citekeys": ["nobody"]})).contains("`nobody`"));
    assert_eq!(why(json!({"citekeys": ["marsh2011"], "form": "poem"})), "unknown form `poem`");
    let styled = |style: &str| json!({"citekeys": ["marsh2011"], "style": style});
    assert_eq!(why(styled("../secret.csl")), "a path cannot leave the vault");
    assert_eq!(why(styled("Styles/none.csl")), "no style at `Styles/none.csl`");
    assert_eq!(why(styled("References/marsh2011.md")), "`style` must be a .csl file");
}

/// Read-only: nothing at all is written in the vault, not even the plugin's settings copied on first run.
#[test]
fn a_read_only_server_leaves_every_byte() {
    let (root, cache, web) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"), server::empty());
    put(&root, ".obsidian/plugins/stacks/data.json", r#"{"referencesFolder": "Sources"}"#);
    put(&root, "Sources/marsh2011.md", TIDES);
    let before = files(&root);
    let mut server = over(&root, &cache, &web, true);
    assert_eq!(ok(&mut server, "library_find", json!({"query": "tides"}))["total"], 1);
    ok(&mut server, "library_cite", json!({"citekeys": ["marsh2011"]}));
    assert_eq!(err(&mut server, "library_add", json!({"identifier": "10.5555/quiet"})), "this server is read-only");
    assert_eq!(files(&root), before);
}

/// The app, or a hand, changes `.stacks/library.json` while the server runs.
#[test]
fn settings_changed_on_disk_are_followed() {
    let (root, cache, web) = (TempDir::new("mcp-library"), TempDir::new("mcp-cache"), crossref());
    let mut server = over(&root, &cache, &web, false);
    put(&root, ".stacks/library.json", r#"{"referencesFolder": "Sources", "defaultStatus": "reading"}"#);
    let made = ok(&mut server, "library_add", json!({"identifier": "10.5555/quiet"}));
    assert_eq!(made["path"], "Sources/quistQuietHarbours2020.md");
    put(&root, ".stacks/library.json", "{ half");
    let why = err(&mut server, "library_find", json!({"query": "quiet"}));
    assert!(why.contains(".stacks/library.json"), "{why}");
}

/// The first call opens the library by itself, with an index in the system's cache folder.
#[test]
fn the_library_opens_on_the_first_call() {
    let (home, root) = (TempDir::new("mcp-home"), TempDir::new("mcp-library"));
    let _home = platform::config::isolate(&home);
    put(&root, "References/marsh2011.md", TIDES);
    let mut server = Server::open(Some(root.to_path_buf()), false);
    assert!(server.shelf.is_none());
    assert_eq!(ok(&mut server, "library_find", json!({"query": "marsh"}))["total"], 1);
    assert!(server.shelf.is_some());
    let mut blind = Server { vault: None, blind: "no vault".into(), read_only: false, shelf: None };
    assert_eq!(err(&mut blind, "library_find", json!({"query": "a"})), "no vault");
}
