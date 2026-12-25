//! Clips of real kinds of pages: a book site, a site that blocks programs, a repository.

use super::*;

const HAIL_MARY: &str = "https://www.goodreads.com/book/show/54493401-project-hail-mary";

fn clip(yaml: &str) -> Setup {
    with(&[("Inbox/c.md", &format!("---\n{yaml}\n---\nclipped text\n"))])
}

#[test]
fn a_book_page_gives_its_author_date_abstract_and_isbn() {
    let s = clip(&format!("source: {HAIL_MARY}\ntitle: Project Hail Mary by Andy Weir | Goodreads"));
    s.answer(|req| match req.url == HAIL_MARY {
        true => Reply::html(include_str!("../fixtures/web/goodreads-book.html")),
        false => Reply::status(404),
    });
    let note = s.filed("Inbox/c.md");
    let get = |key| s.prop(&note, key);
    assert_eq!(get("title"), "Project Hail Mary", "the page's title gives way");
    assert_eq!(get("source"), HAIL_MARY);
    assert_eq!(s.list(&note, "authors"), ["[[Andy Weir]]"]);
    assert_eq!((get("published"), get("year"), get("type")), ("2021-05-04".into(), "2021".into(), "book".into()));
    assert!(get("abstract").starts_with("Ryland Grace is the sole survivor"));
    assert_eq!(get("isbn"), "9780593135204");
    assert!(get("citekey").starts_with("weir") && get("citekey").ends_with("2021"));
}

/// What a robot check leaves of a book's page.
fn robot_check() -> Reply {
    Reply::new(202, "text/html", "<!DOCTYPE html><html><head><title></title></head><body></body></html>")
}

#[test]
fn a_book_whose_page_comes_back_empty_is_found_by_its_title_and_author() {
    let s = clip(
        "title: \"Inside Church Planting Movements: What 25 Years of Asse…\"\n\
         source: https://www.goodreads.com/book/show/242589780-inside?ac=1\nauthor:\n  - \"[[David Garrison]]\"\npublished:",
    );
    s.answer(|req| {
        let record = r#"{"ISBN:9781939124463": {"title": "Inside Church Planting Movements",
            "subtitle": "What 25 Years of Assessments Reveal", "authors": [{"name": "David Garrison"}],
            "publish_date": "2025", "publishers": [{"name": "WIGTake Resources"}]}}"#;
        let found = r#"{"docs": [{"title": "Inside Church Planting Movements",
            "author_name": ["David Garrison"], "isbn": ["9781939124463"]}]}"#;
        match req.url.as_str() {
            url if url.starts_with("https://www.goodreads.com/") => robot_check(),
            url if url.starts_with("https://openlibrary.org/search.json") => Reply::json(found),
            url if url.starts_with("https://openlibrary.org/api/books") => Reply::json(record),
            _ => Reply::status(404),
        }
    });
    let note = s.filed("Inbox/c.md");
    let get = |key| s.prop(&note, key);
    assert_eq!((get("published"), get("year"), get("type")), ("2025".into(), "2025".into(), "book".into()));
    assert_eq!((get("isbn"), get("publisher")), ("9781939124463".into(), "WIGTake Resources".into()));
    assert_eq!(get("title"), "Inside Church Planting Movements: What 25 Years of Assessments Reveal");
    assert!(get("citekey").starts_with("garrison") && get("citekey").ends_with("2025"));
}

#[test]
fn a_book_no_catalogue_knows_keeps_what_the_clipper_saved_and_is_searched_once() {
    let s = clip("title: An Unknown Book\nsource: https://www.goodreads.com/book/show/1-unknown\nauthor: [Ann Author]");
    s.answer(|req| match req.url.as_str() {
        url if url.starts_with("https://www.goodreads.com/") => robot_check(),
        url if url.starts_with("https://openlibrary.org/search.json") => Reply::json(r#"{"docs": []}"#),
        _ => Reply::status(404),
    });
    let note = s.filed("Inbox/c.md");
    assert_eq!((s.prop(&note, "title"), s.prop(&note, "published")), ("An Unknown Book".into(), String::new()));
    assert_eq!(s.urls().iter().filter(|u| u.starts_with("https://openlibrary.org/search.json")).count(), 1);
}

#[test]
fn a_site_that_blocks_programs_falls_back_on_what_the_clipper_saved() {
    let s = clip(
        "title: Project Hail Mary\nsource: https://www.kobo.com/us/en/ebook/project-hail-mary\n\
         author: [\"[[Andy Weir]]\"]\npublished: 2021-05-04\ndescription: A lone astronaut must save the earth.",
    );
    s.answer(|_| Reply::new(403, "text/html", "<html><head><title>Challenged | Kobo.com</title></head></html>"));
    let note = s.filed("Inbox/c.md");
    assert_eq!(s.list(&note, "authors"), ["[[Andy Weir]]"]);
    assert_eq!(s.prop(&note, "published"), "2021-05-04");
    assert_eq!(s.prop(&note, "abstract"), "A lone astronaut must save the earth.");
    assert_eq!(note, "References/weirProjectHailMary2021.md");
}

#[test]
fn a_robot_check_answered_with_200_is_not_taken_for_the_page() {
    let s = clip("source: https://shop.example/item\ntitle: Real Title");
    s.answer(page(
        "<html><head><title>Just a moment...</title><meta name=\"description\" content=\"Checking your browser\"></head></html>",
    ));
    let note = s.filed("Inbox/c.md");
    assert_eq!((s.prop(&note, "title"), s.prop(&note, "abstract")), ("Real Title".into(), String::new()));
}

#[test]
fn a_repository_gives_its_name_owner_date_and_description() {
    let s = clip(
        "title: \"GitHub - example-user/obsidian-library: A full featured library plugin for Obsidian\"\n\
         source: https://github.com/example-user/obsidian-library\nauthor:\npublished:\n\
         description: A full featured library plugin for Obsidian. Contribute on GitHub.",
    );
    s.answer(|req| match req.url.as_str() {
        "https://api.github.com/repos/example-user/obsidian-library" => {
            Reply::json(include_str!("../fixtures/web/github-repo.json"))
        }
        "https://api.github.com/users/example-user" => Reply::json(include_str!("../fixtures/web/github-user.json")),
        _ => Reply::status(404),
    });
    let note = s.filed("Inbox/c.md");
    let get = |key| s.prop(&note, key);
    assert_eq!((get("title"), get("type")), ("obsidian-library".into(), "software".into()));
    assert_eq!(s.list(&note, "authors"), ["[[Ada Lovelace]]"]);
    assert_eq!((get("published"), get("journal")), ("2026-11-08".into(), "GitHub".into()));
    assert_eq!(get("abstract"), "A full featured library plugin for Obsidian");
    assert_eq!(get("status"), "shelved");
}

#[test]
fn the_clip_fills_what_the_page_lacks_under_the_library_s_names() {
    let s = clip("source: https://blog.example/p\ntitle: Clip\ndate: March 3, 2024\nsummary: What it says.");
    s.answer(page("<html><head><title>Post</title></head></html>"));
    let note = s.filed("Inbox/c.md");
    assert_eq!((s.prop(&note, "published"), s.prop(&note, "title")), ("2024-03-03".into(), "Post".into()));
    assert_eq!(s.prop(&note, "abstract"), "What it says.");
}

#[test]
fn a_page_without_a_title_does_not_replace_the_clip_s_title_with_its_address() {
    let s = clip("source: https://blog.example/p\ntitle: Real Title");
    s.answer(page("<html><body>x</body></html>"));
    let note = s.filed("Inbox/c.md");
    assert_eq!(s.prop(&note, "title"), "Real Title");
}
