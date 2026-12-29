//! The doubles of `common` keep the promises of the traits, so that other tests can rest on them.

mod common;

use common::*;
use futures::future::{join, select_all};
use library::traits::{Clock, Http, HttpError, LibraryError, Request, VaultAccess};

fn ask(url: &str, timeout_ms: u64) -> Request {
    Request { url: url.to_string(), headers: vec![("a".into(), "b".into())], timeout_ms }
}

#[test]
fn a_name_is_taken_whatever_its_case_or_accents() {
    let vault = MemoryVault::with(&[("Refs/Caf\u{e9}.md", "x")]);
    let taken = path("refs/CAFE\u{301}.md");
    assert_eq!(vault.create(&taken, b"y"), Err(LibraryError::NameTaken(taken.clone())));
    vault.put("b.md", "b");
    assert_eq!(vault.rename(&path("b.md"), &taken), Err(LibraryError::NameTaken(taken.clone())));
    assert!(vault.exists(&taken));
    vault.write(&taken, "z").unwrap();
    assert_eq!(vault.paths(), ["Refs/Caf\u{e9}.md", "b.md"], "a write keeps the spelling");
    assert_eq!(vault.text("Refs/Caf\u{e9}.md").as_deref(), Some("z"));
    vault.rename(&path("b.md"), &path("B.md")).unwrap();
    assert!(vault.paths().contains(&"B.md".to_string()), "a file may change its own case");
}

#[test]
fn files_folders_and_the_trash() {
    let vault = MemoryVault::with(&[("a/b/c.md", "c"), ("a.md", "a"), (".stacks/x.json", "{}"), ("a/d.pdf", "")]);
    let listed = |folder| vault.list(&path(folder)).unwrap().iter().map(|p| p.to_string()).collect::<Vec<_>>();
    assert_eq!(listed(""), ["a.md", "a/b/c.md", "a/d.pdf"]);
    assert_eq!(listed("a"), ["a/b/c.md", "a/d.pdf"]);
    assert!(listed("none").is_empty() && vault.exists(&path(".stacks/x.json")) && vault.exists(&path("a/b")));
    for blocked in ["a", "a.md/x.md"] {
        assert!(matches!(vault.create(&path(blocked), b""), Err(LibraryError::NameTaken(_))), "{blocked}");
    }
    vault.trash(&path("A.md")).unwrap();
    assert_eq!((vault.trashed(), vault.text("a.md")), (vec!["a.md".to_string()], None));
    assert_eq!(vault.trash(&path("a.md")), Err(LibraryError::NotFound(path("a.md"))));
    vault.put("bin", [0xff]);
    assert!(matches!(vault.read(&path("bin")), Err(LibraryError::Invalid(_))));
    let before = vault.modified_ms(&path("bin")).unwrap();
    vault.write_bytes(&path("bin"), b"x").unwrap();
    assert!(vault.modified_ms(&path("bin")).unwrap() > before);
    vault.set_modified("bin", 5);
    assert_eq!(vault.modified_ms(&path("bin")), Some(5));
}

#[test]
fn a_rename_takes_its_links_along() {
    let vault = MemoryVault::with(&[
        ("Refs/old.md", "see [[old#^x]]"),
        ("n.md", "[[old|O]] [[Refs/old]] [o](Refs/old.md) [[older]] `[[old]]`"),
        ("still.md", "[[older]]"),
    ]);
    let untouched = vault.modified_ms(&path("still.md"));
    vault.rename_and_relink(&path("Refs/old.md"), &path("Refs/new.md")).unwrap();
    assert_eq!(vault.text("Refs/new.md").as_deref(), Some("see [[new#^x]]"));
    assert_eq!(vault.text("n.md").as_deref(), Some("[[new|O]] [[new]] [o](new.md) [[older]] `[[old]]`"));
    assert_eq!(vault.modified_ms(&path("still.md")), untouched);
}

#[test]
fn a_vault_fails_where_it_is_told_to() {
    let vault = MemoryVault::with(&[("a.md", "a")]);
    let full = LibraryError::Io("full".into());
    vault.fail_once(Op::Write, "", full.clone());
    assert_eq!(vault.write(&path("a.md"), "b"), Err(full.clone()));
    vault.write(&path("a.md"), "b").unwrap();
    vault.fail(Op::Read, "a.md", full.clone());
    assert_eq!([vault.read(&path("a.md")), vault.read(&path("a.md"))], [Err(full.clone()), Err(full)]);
    vault.heal();
    assert_eq!(vault.read(&path("a.md")).as_deref(), Ok("b"));
    assert_eq!(vault.log(), [(Op::Write, "a.md".to_string())], "what failed did not happen");
}

#[test]
fn the_network_answers_and_remembers() {
    let http = FakeHttp::routes(vec![
        ("ok.example", Reply::json("{}").header("x-a", "1")),
        ("down.example", Reply::offline()),
        ("late.example", Reply::html("<p>").after(5000)),
        ("never.example", Reply::never()),
    ]);
    let ok = run(http.send(ask("https://ok.example/x", 1000))).unwrap();
    assert_eq!((ok.status, ok.content_type.as_deref()), (200, Some("application/json")));
    assert!(ok.headers.contains(&("x-a".into(), "1".into())));
    assert_eq!(run(http.send(ask("https://other.example", 1000))).unwrap().status, 404);
    assert!(matches!(run(http.send(ask("https://down.example", 1000))), Err(HttpError::Offline(_))));
    assert_eq!(run(http.send(ask("https://late.example", 1000))).unwrap_err(), HttpError::Timeout);
    assert_eq!(run(http.send(ask("https://late.example", 9000))).unwrap().body, b"<p>");
    assert_eq!(run(http.send(ask("https://never.example", 9000))).unwrap_err(), HttpError::Timeout);
    assert_eq!(http.urls()[0], "https://ok.example/x");
    assert_eq!((http.calls().len(), http.calls()[0].timeout_ms), (6, 1000));
}

#[test]
fn the_shortest_delay_ends_first() {
    let http = FakeHttp::routes(vec![("slow", Reply::json("1").after(50)), ("fast", Reply::json("2").after(10))]);
    let (first, _, rest) = run(select_all([http.send(ask("slow", 100)), http.send(ask("fast", 100))]));
    assert_eq!(first.unwrap().body, b"2");
    assert_eq!(run(join(select_all(rest), async {})).0.0.unwrap().body, b"1");
}

#[test]
fn the_clock_stands_still_until_moved() {
    let clock = FixedClock::at(2026, 1, 31);
    assert_eq!((clock.today().to_string().as_str(), clock.now_ms()), ("2026-01-31", 1_769_817_600_000));
    clock.advance(5);
    assert_eq!(clock.now_ms(), 1_769_817_600_005);
}
