//! Notes from a web clipper: what waits, what is kept, and what a lookup may replace.

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use library::{citation::note_to_csl, identifiers::IdentifierKind, properties::PropertyNames};

use super::*;

const NEWS: &str = r#"<script type="application/ld+json">{"@type":"NewsArticle","headline":"Remote Title",
    "description":"Remote summary.","isPartOf":{"@type":"WebSite","name":"Remote Site"},
    "author":{"@type":"Person","name":"Ana Lima"}}</script>"#;

#[test]
fn a_clip_whose_lookup_gets_no_answer_waits_and_is_filed_once_online() {
    let clip = "---\nurl: https://example.com/offline\ntitle: Offline Thing\n---\n";
    let s = with(&[("Inbox/clip.md", clip)]);
    s.offline();
    for mode in [Mode::Automatic, Mode::Asked] {
        assert_eq!(s.process("Inbox/clip.md", mode), Ok(Outcome::Offline));
    }
    assert_eq!((s.paths(), s.text("Inbox/clip.md")), (vec!["Inbox/clip.md".to_string()], clip.to_string()));
    s.answer(page("<title>Offline Thing</title>"));
    assert_eq!(s.filed("Inbox/clip.md"), "References/OfflineThing.md");
}

#[test]
fn a_clip_keeps_its_body_and_its_own_values_stand_in_when_the_lookup_fails() {
    let body = "\n# On Silos\n\nThe clipped article, with [a link](https://blog.example/x) and ![img](https://blog.example/i.png).  \n";
    let clip = format!(
        "---\ntitle: On Silos\nsource: https://blog.example/silos\nauthor:\n  - \"[[Jane Amberg]]\"\n\
         published: 2025-03-01\ncreated: 2025-03-02\ndescription: Why silos form.\ntags:\n  - clippings\n---\n{body}"
    );
    let s = with(&[("Inbox/On Silos.md", &clip)]);
    s.answer(|_| Reply::status(503));
    let note = s.filed("Inbox/On Silos.md");
    let get = |key| s.prop(&note, key);
    assert_eq!((get("title"), get("published"), get("year")), ("On Silos".into(), "2025-03-01".into(), "2025".into()));
    assert_eq!(s.list(&note, "authors"), ["[[Jane Amberg]]"]);
    assert_eq!((get("abstract"), get("url")), ("Why silos form.".into(), "https://blog.example/silos".into()));
    assert_eq!(get("status"), "shelved");
    // Every line the clipper wrote is still there, as it was.
    assert!(s.text(&note).starts_with(clip.split("---\n\n").next().unwrap()));
    assert!(s.text(&note).ends_with(&format!("---\n{body}")));
}

#[test]
fn a_doi_the_clipper_saved_finds_the_work_when_the_site_turns_us_away() {
    let clip = "---\nsource: https://publisher.example/article/1\ntitle: Page title | Publisher\n\
                doi: 10.1000/blocked\n---\nBody.\n";
    let s = with(&[("Inbox/c.md", clip)]);
    let known = crossref("10.1000/blocked", "The Real Title");
    s.answer(move |req| {
        let blocked = || Reply::new(403, "text/html", "<title>Just a moment...</title>");
        if req.url.starts_with("https://api.crossref.org/") { known(req) } else { blocked() }
    });
    let note = s.filed("Inbox/c.md");
    assert_eq!(s.prop(&note, "title"), "The Real Title");
    assert_eq!(s.list(&note, "authors"), ["[[Ada Lovelace]]"]);
    assert_eq!(s.prop(&note, "source"), "https://publisher.example/article/1");
    assert!(s.text(&note).ends_with("---\nBody.\n"));
}

#[test]
fn edits_made_to_a_clip_during_its_lookup_are_kept() {
    let clip = "---\nsource: https://news.example/story\ntitle: Clipper Title\nabstract: Clipper summary…\n\
                journal: Clipper Site\n---\nbody\n";
    let s = with(&[("Inbox/s.md", clip)]);
    let vault = s.vault.clone();
    s.answer(move |_| {
        let edited = clip.replace("Clipper Title", "My Title").replace("Clipper summary…", "My summary");
        vault.disk.put("Inbox/s.md", edited.replace("body\n", "body\nmore\n"));
        Reply::html(NEWS)
    });
    let note = s.filed("Inbox/s.md");
    let get = |key| s.prop(&note, key);
    assert_eq!((get("title"), get("abstract")), ("My Title".into(), "My summary".into()));
    assert_eq!(get("journal"), "Remote Site", "an untouched value of the clipper is still replaced");
    assert_eq!(s.list(&note, "authors"), ["[[Ana Lima]]"]);
    assert!(s.text(&note).ends_with("---\nbody\nmore\n"));
}

#[test]
fn a_clip_pointed_at_another_page_during_its_lookup_is_left() {
    let s = with(&[("Inbox/s.md", "---\nsource: https://news.example/one\n---\n")]);
    let vault = s.vault.clone();
    let other = "---\nsource: https://news.example/two\n---\n";
    s.answer(move |_| {
        vault.disk.put("Inbox/s.md", other);
        Reply::html(NEWS)
    });
    assert_eq!(s.automatic("Inbox/s.md"), Outcome::Changed);
    assert_eq!((s.paths(), s.text("Inbox/s.md")), (vec!["Inbox/s.md".to_string()], other.to_string()));
}

#[test]
fn a_note_without_a_web_address_stays() {
    for text in ["", "just text", "---\ntitle: T\nurl: ftp://a\nsource: 5\n---\n", "---\nurl: [The Economist]\n---\n"] {
        let s = with(&[("Inbox/n.md", text)]);
        assert_eq!(s.automatic("Inbox/n.md"), Outcome::NoUrl, "{text:?}");
        assert!(s.urls().is_empty() && s.vault.disk.log().is_empty());
    }
}

#[test]
fn the_property_that_waits_for_the_address_is_one_the_note_has() {
    for (text, name) in [
        ("text", Some("url")),
        ("---\nsource:\n---\n", Some("source")),
        ("---\nurl: https://a.example\n---\n", None),
        ("---\nurl: a: b\n---\n", None),
        // What was meant as an address is corrected where it is.
        ("---\nsource: www.example.org\n---\n", Some("source")),
        ("---\nsource: www.quiet.example/a/page?of=it\n---\n", Some("source")),
        ("---\nsource: htp://quiet.example\n---\n", Some("source")),
        ("---\nsource: http:/quiet\n---\n", Some("source")),
        ("---\nsource: HTTPS//quiet.example/a\n---\n", Some("source")),
        // A dot is not enough, whatever follows: the address goes in a free property, or in an empty one.
        ("---\nurl: quiet.example\n---\n", Some("source")),
        ("---\nurl: quiet.example/page\nsource:\n---\n", Some("source")),
        ("---\nurl: The Economist\nsource:\n---\n", Some("source")),
        // Each holds an address already.
        ("---\nsource:\n  - https://a.example\n---\n", None),
    ] {
        let s = with(&[("Inbox/n.md", text)]);
        assert_eq!(s.inbox.address_property(&path("Inbox/n.md")).as_deref(), name, "{text:?}");
    }
}

/// What someone wrote for another reason is not offered to be typed over: the address goes in a property of its own.
#[test]
fn a_property_that_holds_something_else_does_not_wait_for_the_address() {
    let mut typed_over = Vec::new();
    for value in [
        "The Economist",
        "Kindle",
        "true",
        "5",
        "2025-03-01",
        "\"[[Un livre]]\"",
        "10.1000/quiet",
        "kindle://book/7",
        "someone@quiet.example",
        "J.Smith",
        "jane.doe",
        "quiet.example",
        "quiet.example/page",
        "quiet.example?of=it",
        "quiet.example:8080/#part",
        "node.js",
        "livre.pdf",
        "slides.pptx",
        "data.xlsx",
        "Articles/livre.v2.pdf",
        "notes/page.md",
        "notes.old/page.md",
        "\"livre.pdf#page=3\"",
        "http/2",
        "https",
        "\"http: le protocole\"",
        "[The Economist]",
        "[quiet.example]",
        "|\n  Un\n  Deux",
        "\n  name: The Economist",
    ] {
        for (has, free) in [("source", "url"), ("url", "source")] {
            let s = with(&[("Inbox/n.md", &format!("---\n{has}: {value}\n---\n"))]);
            if s.inbox.address_property(&path("Inbox/n.md")).as_deref() != Some(free) {
                typed_over.push(format!("{has}: {value}"));
            }
        }
    }
    assert!(typed_over.is_empty(), "{typed_over:?}");
    // Nowhere to put it: no field is offered over what is there.
    let s = with(&[("Inbox/n.md", "---\nurl: Kindle\nsource: The Economist\n---\n")]);
    assert_eq!(s.inbox.address_property(&path("Inbox/n.md")), None);
}

/// The address is there to see: the clip is filed, and another of the same page is recognised.
#[test]
fn an_address_in_a_list_is_the_address() {
    let clip = "---\ntitle: Ports\nurl:\n  - The Economist\n  - https://a.example/ports\n---\nbody\n";
    let again = "---\ntitle: Ports, again\nsource: [\"https://a.example/ports/\"]\n---\n";
    let s = with(&[("Inbox/one.md", clip), ("Inbox/two.md", again)]);
    s.answer(|_| Reply::status(503));
    let note = s.filed("Inbox/one.md");
    assert_eq!(s.list(&note, "url"), ["The Economist", "https://a.example/ports"]);
    assert!(s.text(&note).starts_with(clip.split("---\nbody").next().unwrap()));
    // It is the address of the reference too.
    let id = s.library.identifier_of(&path(&note)).unwrap();
    assert_eq!((id.kind, id.value.as_str()), (IdentifierKind::Url, "https://a.example/ports"));
    let cited = note_to_csl(s.library.properties(&path(&note)).as_slice(), &PropertyNames::default()).unwrap();
    assert_eq!(cited.url.as_deref(), Some("https://a.example/ports"));
    s.clock.advance(600_000);
    assert_eq!(s.automatic("Inbox/two.md"), Outcome::Duplicate(path(&note)));
}

#[test]
fn a_note_whose_properties_cannot_be_read_stays_and_says_why() {
    let broken = "---\nurl: https://a.example\ntitle: a: b\n---\n";
    let s = with(&[("Inbox/n.md", broken)]);
    assert!(matches!(s.process("Inbox/n.md", Mode::Automatic), Err(LibraryError::Invalid(_))));
    assert_eq!(s.text("Inbox/n.md"), broken);
    assert!(s.urls().is_empty());
}

/// The plugin counts what waits there as references: two clips of one page would each keep the other from
/// being filed, and a note filed would stay in the inbox.
#[test]
fn what_waits_in_an_inbox_inside_the_references_folder_is_not_a_reference() {
    let clip = "---\nurl: https://a.example\ntitle: One Thing\n---\n";
    let (one, two) = ("References/New/one.md", "References/New/two.md");
    let s = setup_with(&[(one, clip), (two, clip)], Arc::new(FakePdf(None)), |s| {
        s.inbox_folder = "References/New".to_string();
    });
    s.answer(|_| Reply::status(503));
    assert!(s.references().is_empty() && !s.completer.awaits(&path(one)), "only the inbox works on it");
    assert_eq!(s.filed(one), "References/OneThing.md");
    assert_eq!(s.automatic(two), Outcome::Duplicate(path("References/OneThing.md")));
}

/// The clip is read for its lookup, once more under the lock, then twice by the edit itself. An edit after
/// any of these but the last is kept. After the last there is only the write: `edit_text` cannot see a save
/// that falls between the two.
#[test]
fn an_edit_before_the_last_check_is_never_lost() {
    let clip = "---\nsource: https://news.example/story\ntitle: T\n---\nbody\n";
    for nth in 1..=3 {
        let s = with(&[("Inbox/s.md", clip)]);
        s.answer(page(NEWS));
        let reads = AtomicUsize::new(0);
        s.vault.after_read(move |disk, file| {
            if file.as_str() == "Inbox/s.md" && reads.fetch_add(1, SeqCst) + 1 == nth {
                disk.put("Inbox/s.md", clip.replace("body", "body, typed late"));
            }
        });
        let note = s.filed("Inbox/s.md");
        assert!(s.text(&note).ends_with("---\nbody, typed late\n"), "{nth}");
        assert_eq!(s.paths(), [note]);
    }
}
