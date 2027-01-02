#![allow(clippy::disallowed_methods)]

mod common;

use std::fs;

use common::{Draw, path, setup};
use logic::{
    documents::{Page, Wanted},
    search::FindOptions,
};
use store::index::{
    FileRow,
    documents::{Content, Documents, Following, Reading},
};

fn pages(texts: &[&str]) -> Vec<Page> {
    texts.iter().enumerate().map(|(i, text)| Page { number: Some(i + 1), text: text.to_string() }).collect()
}

fn file(name: &str) -> FileRow {
    FileRow { path: path(name), disk_name: name.to_string(), size: 7, mtime_ns: 9 }
}

fn read(documents: &mut Documents, name: &str, hash: &str, texts: &[&str], part: usize) -> Content {
    let content = documents.place(&file(name), hash).unwrap();
    for some in pages(texts).chunks(part) {
        documents.begin(content.id).unwrap();
        documents.add(content.id, some).unwrap();
    }
    documents.finish(content.id, Reading::Read).unwrap();
    content
}

fn search(documents: &mut Documents, query: &str) -> Vec<(String, usize)> {
    let wanted = Wanted::new(query, FindOptions::default()).unwrap();
    let pages = documents.pages_with(wanted.grams()).unwrap();
    let mut out = Vec::new();
    for (path, content) in documents.files().unwrap() {
        let mut following = Following::default();
        for ord in pages.get(&content.id).into_iter().flatten() {
            let (page, next) = documents.page(content.id, *ord, &mut following).unwrap().unwrap();
            out.extend(wanted.find(&page, &next, 0, usize::MAX).0.iter().map(|p| (path.to_string(), p.page.unwrap())));
        }
    }
    out
}

fn at(found: &[(&str, usize)]) -> Vec<(String, usize)> {
    found.iter().map(|(name, page)| (name.to_string(), *page)).collect()
}

#[test]
fn a_phrase_is_found_over_the_pages_however_they_were_added() {
    let s = setup("documents-parts");
    let index = s.index();
    assert!(Documents::existing(index.file()).unwrap().is_none(), "none is made to be asked");
    let mut documents = Documents::open(index.file()).unwrap();
    let texts = ["of the cov-\n", "", " \n", "enant of\n", "grace, \"quoted\" and more\n", "λόγος"];
    for part in 1..=texts.len() {
        read(&mut documents, &format!("{part}.pdf"), &format!("h{part}"), &texts, part);
    }
    let every = |page: usize| (1..=texts.len()).map(|part| (format!("{part}.pdf"), page)).collect::<Vec<_>>();
    assert_eq!(search(&mut documents, "covenant of grace"), every(1));
    assert_eq!(search(&mut documents, "grace, \"quoted\""), every(5));
    assert_eq!(search(&mut documents, "ΛΌΓΟΣ"), every(6));
    assert_eq!(
        search(&mut documents, "of"),
        every(1).into_iter().flat_map(|(f, _)| [(f.clone(), 1), (f, 4)]).collect::<Vec<_>>()
    );
    assert_eq!(search(&mut documents, "covenant of wrath"), []);
}

#[test]
fn a_page_read_later_is_known_to_the_pages_before_it() {
    let s = setup("documents-later");
    let index = s.index();
    let mut documents = Documents::open(index.file()).unwrap();
    let last = format!("grace {}", "and more of it ".repeat(140));
    let phrase = |blank: usize| {
        let mut texts = vec!["nothing here\n"; 49 - blank];
        texts.push("the covenant of\n");
        texts.extend(vec![" \n"; blank]);
        texts.push(&last);
        texts
    };
    for (blank, part) in [(0, 51), (0, 50), (0, 7), (3, 51), (3, 50), (3, 1)] {
        let name = format!("{blank} {part}.pdf");
        read(&mut documents, &name, &name, &phrase(blank), part);
        let found = search(&mut documents, "covenant of grace");
        assert_eq!(found, at(&[(&name, 50 - blank)]), "{blank} blank pages, added {part} at a time");
        documents.forget(&[path(&name)]).unwrap();
    }
}

#[test]
fn blank_pages_cost_no_more_than_others() {
    let s = setup("documents-blank");
    let index = s.index();
    let mut documents = Documents::open(index.file()).unwrap();
    for blank in ["", " \n"] {
        let mut texts = vec![blank; 1_500];
        texts[0] = "a cover";
        let start = std::time::Instant::now();
        read(&mut documents, "a.pdf", &format!("one{blank}"), &texts, 50);
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "{blank:?} added in {:?}", start.elapsed());
        let start = std::time::Instant::now();
        assert_eq!(search(&mut documents, "v"), at(&[("a.pdf", 1)]));
        assert!(start.elapsed() < std::time::Duration::from_secs(5), "{blank:?} searched in {:?}", start.elapsed());
    }
}

#[test]
fn a_content_is_kept_while_a_file_holds_it() {
    let s = setup("documents-moved");
    let index = s.index();
    let mut documents = Documents::open(index.file()).unwrap();
    let first = read(&mut documents, "a.pdf", "one", &["the keeper"], 1);
    let copy = documents.place(&file("b.pdf"), "one").unwrap();
    assert_eq!((copy.id, copy.reading, copy.done), (first.id, Reading::Read, 1));
    documents.forget(&[path("a.pdf")]).unwrap();
    assert_eq!(search(&mut documents, "keeper"), at(&[("b.pdf", 1)]));
    read(&mut documents, "b.pdf", "two", &["the sailor"], 1);
    assert_eq!(search(&mut documents, "keeper"), []);
    assert_eq!(search(&mut documents, "sailor"), at(&[("b.pdf", 1)]));
    assert_eq!(documents.known().unwrap()[&path("b.pdf")], Some((7, 9)));
    documents.forget(&[path("b.pdf")]).unwrap();
    assert_eq!(documents.place(&file("c.pdf"), "two").unwrap().reading, Reading::Read);
    documents.forget(&[path("c.pdf")]).unwrap();
    documents.sweep(Some("tw")).unwrap();
    assert_eq!(documents.pages_with(&[]).unwrap().len(), 1, "spared");
    documents.sweep(None).unwrap();
    assert!(documents.pages_with(&[]).unwrap().is_empty() && documents.pages_with(&["sai".into()]).unwrap().is_empty());
    documents.add(first.id, &pages(&["late"])).unwrap();
    assert!(documents.pages_with(&[]).unwrap().is_empty());
}

#[test]
fn a_reading_cut_short_is_known() {
    let s = setup("documents-cut");
    let index = s.index();
    let place = |documents: &mut Documents| documents.place(&file("a.pdf"), "one").unwrap();
    let mut documents = Documents::open(index.file()).unwrap();
    let content = place(&mut documents);
    documents.begin(content.id).unwrap();
    documents.add(content.id, &pages(&["the keeper"])).unwrap();
    for _ in 0..2 {
        documents.begin(content.id).unwrap();
    }
    drop(documents);
    let mut documents = Documents::open(index.file()).unwrap();
    let now = place(&mut documents);
    assert_eq!((now.reading, now.tries, now.done), (Reading::Under, 2, 1));
    assert_eq!(search(&mut documents, "keeper").len(), 1, "what was read is searched already");
    documents.finish(content.id, Reading::Damaged).unwrap();
    assert_eq!((place(&mut documents).reading, search(&mut documents, "keeper").len()), (Reading::Damaged, 1));
}

#[test]
fn a_search_does_not_wait_for_a_write() {
    let s = setup("documents-busy");
    let index = s.index();
    let mut documents = Documents::open(index.file()).unwrap();
    read(&mut documents, "a.pdf", "one", &["the keeper"], 1);
    let other = rusqlite::Connection::open(documents.file()).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let start = std::time::Instant::now();
    assert_eq!(search(&mut Documents::open(index.file()).unwrap(), "keeper").len(), 1);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn one_process_reads() {
    let s = setup("documents-alone");
    let index = s.index();
    let (one, two) = (Documents::open(index.file()).unwrap(), Documents::open(index.file()).unwrap());
    let place = one.alone();
    assert!(place.is_some() && two.alone().is_none());
    drop(place);
    assert!(two.alone().is_some());
}

#[test]
fn a_damaged_file_is_made_again_and_the_index_is_left_alone() {
    let s = setup("documents-damaged");
    let index = s.index();
    let dump = index.dump();
    let mut documents = Documents::open(index.file()).unwrap();
    let long = "the keeper counts the ships. ".repeat(300);
    read(&mut documents, "a.pdf", "one", &[long.as_str(); 20], 5);
    let place = documents.file().to_path_buf();
    drop(documents);
    let mut draw = Draw(5);
    let mut bytes = fs::read(&place).unwrap();
    bytes[4096..].iter_mut().for_each(|byte| *byte = draw.below(256) as u8);
    fs::write(&place, bytes).unwrap();
    if let Ok(mut documents) = Documents::open(index.file()) {
        assert!(documents.files().is_err() || documents.pages_with(&["kee".into()]).is_err());
        assert!(documents.files().unwrap().is_empty(), "made again at once");
    }
    fs::write(&place, "not a database at all, and long enough to be looked at").unwrap();
    let mut documents = Documents::open(index.file()).unwrap();
    assert!(documents.files().unwrap().is_empty());
    read(&mut documents, "a.pdf", "one", &["the keeper"], 1);
    assert_eq!(search(&mut documents, "keeper").len(), 1);
    assert_eq!(s.index().dump(), dump);
}
