use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use host::{CaughtUp, Unsearched, catch_up_documents, find_in_documents, unsearched};
use logic::{
    documents::{Page, Wanted},
    search::FindOptions,
};
use store::index::{
    FileRow,
    documents::{Documents, Reading},
};

use super::{
    made::{Options, PageOf, build_pdf, text},
    *,
};

fn pdf(pages: &[&[&str]]) -> Vec<u8> {
    let line = |(i, line): (usize, &&'static str)| text(72., 700. - 14. * i as f64, line);
    let pages: Vec<Vec<&'static str>> =
        pages.iter().map(|lines| lines.iter().map(|l| &*Box::leak(l.to_string().into_boxed_str())).collect()).collect();
    let pages: Vec<PageOf> = pages
        .iter()
        .map(|lines| PageOf { text: lines.iter().enumerate().map(line).collect(), annots: vec![] })
        .collect();
    build_pdf(&pages, &Options::default())
}

fn catch_up(d: &Disk) -> usize {
    d.index.write(|index| index.refresh()).unwrap();
    let mut asked = 0;
    let done = catch_up_documents(&d.index, &mut |_, total| {
        asked = total;
        true
    });
    assert!(matches!(done.unwrap(), CaughtUp::Whole { .. }));
    asked
}

fn search_with(d: &Disk, query: &str, options: FindOptions) -> Vec<(String, Option<usize>, String)> {
    let wanted = Wanted::new(query, options).unwrap();
    let found = find_in_documents(&d.index, &wanted, &|_| true, &AtomicBool::new(false)).unwrap();
    let all = |f: host::FoundDocument| f.passages.into_iter().map(move |p| (f.path.to_string(), p.page, p.text));
    found.into_iter().flat_map(all).collect()
}

fn search(d: &Disk, query: &str) -> Vec<(String, Option<usize>, String)> {
    search_with(d, query, FindOptions::default())
}

fn left_out(d: &Disk) -> Unsearched {
    unsearched(&d.index, &|_| true).unwrap()
}

#[test]
fn a_phrase_in_a_pdf_of_the_vault_is_found_with_its_page() {
    if !made::pdfium() {
        return;
    }
    let d = disk(&[("Note.md", "The keeper.\n")]);
    assert_eq!(catch_up(&d), 0);
    let base = d.index.read(|index| index.file().with_file_name("documents.sqlite"));
    assert!(!base.exists(), "no document, no database");
    let paper = pdf(&[
        &["A first page"],
        &["The keeper counts the inter-", "views of the ships and writes the"],
        &["weather in his book."],
    ]);
    put(&d.root, "papers/b paper.PDF", &paper);
    assert_eq!(left_out(&d).waiting, 0, "the index does not know it yet");
    assert_eq!(catch_up(&d), 1);
    let at = |page, text: &str| [("papers/b paper.PDF".to_string(), Some(page), text.to_string())];
    let first = "The keeper counts the inter-views of the ships and writes the";
    assert_eq!(search(&d, "counts the interviews"), at(2, first));
    assert_eq!(search(&d, "writes the weather")[0].1, Some(2), "over the end of the page");
    assert_eq!(search(&d, "WEATHER IN"), at(3, "weather in his book."));
    let (case, regex) =
        (FindOptions { case: true, ..Default::default() }, FindOptions { regex: true, ..Default::default() });
    assert!(search_with(&d, "WEATHER", case).is_empty());
    assert_eq!(search_with(&d, r"bo+k\.", regex).len(), 1);
    assert_eq!(catch_up(&d), 0);
    let content = || Documents::open(&d.index.read(|index| index.file().to_path_buf())).unwrap().files().unwrap()[0].1;
    let was = content();
    fs::rename(d.root.join("papers/b paper.PDF"), d.root.join("moved.pdf")).unwrap();
    catch_up(&d);
    assert_eq!((content(), was.reading, was.done), (was, Reading::Read, 3));
    assert_eq!(search(&d, "weather in")[0].0, "moved.pdf");
    put(&d.root, "moved.pdf", pdf(&[&["Another text entirely"]]));
    catch_up(&d);
    assert!(search(&d, "weather").is_empty() && search(&d, "another text").len() == 1);
    fs::remove_file(d.root.join("moved.pdf")).unwrap();
    d.index.write(|index| index.refresh()).unwrap();
    let gone = catch_up_documents(&d.index, &mut |_, _| true).unwrap();
    assert_eq!(gone, CaughtUp::Whole { changed: true }, "a search is to be done again");
    assert!(search(&d, "another text").is_empty());
    assert_eq!(d.names(), ["Note.md"], "nothing is written in the vault");
}

fn store_of(d: &Disk) -> Documents {
    Documents::open(&d.index.read(|index| index.file().to_path_buf())).unwrap()
}

fn kept(d: &Disk, name: &str, text: &str) {
    let file = FileRow { path: path(name), disk_name: name.to_string(), size: 1, mtime_ns: 1 };
    let mut store = store_of(d);
    let content = store.place(&file, name).unwrap();
    store.add(content.id, &[Page { number: Some(1), text: text.to_string() }]).unwrap();
    store.finish(content.id, Reading::Read).unwrap();
}

#[test]
fn a_search_lists_no_more_than_it_says() {
    let d = disk(&[]);
    for n in 0..24 {
        kept(&d, &format!("{n:02}.pdf"), &"a\n".repeat(300));
    }
    kept(&d, "30.pdf", &"a\n".repeat(199));
    assert_eq!(search(&d, "a").len(), 4_999);
    kept(&d, "40.pdf", &"a\n".repeat(300));
    kept(&d, "50.pdf", "a\n");
    let found = search(&d, "a");
    assert_eq!((found.len(), found[4_999].0.as_str()), (5_000, "40.pdf"));
}

#[test]
fn a_line_without_end_is_not_copied_for_each_place() {
    let d = disk(&[]);
    kept(&d, "a.pdf", &"a".repeat(8 * 1024));
    let found = search(&d, "a");
    assert_eq!(found.len(), 200);
    let copied: usize = found.iter().map(|(_, _, text)| text.len()).sum();
    assert!(copied <= 200 * 1_500, "{copied}");
    let regex = FindOptions { regex: true, ..Default::default() };
    assert!(search_with(&d, "a+", regex)[0].2.len() <= 1_500);
}

#[test]
fn a_document_changed_and_not_read_is_not_searched() {
    let d = disk(&[("a.epub", "not a book")]);
    d.index.write(|index| index.refresh()).unwrap();
    let file = d.index.read(|index| index.files()).remove(0);
    let hash = format!("Epub {}", library::roundtrip::sha256(b"not a book"));
    let content = store_of(&d).place(&file, &hash).unwrap();
    store_of(&d).add(content.id, &[Page { number: None, text: "the keeper".into() }]).unwrap();
    store_of(&d).finish(content.id, Reading::Read).unwrap();
    assert_eq!((search(&d, "keeper").len(), left_out(&d).waiting), (1, 0));
    put(&d.root, "a.epub", "another book");
    d.index.write(|index| index.refresh()).unwrap();
    fs::remove_file(d.root.join("a.epub")).unwrap();
    for _ in 0..2 {
        let done = catch_up_documents(&d.index, &mut |_, _| true).unwrap();
        assert_eq!(done, CaughtUp::Whole { changed: true });
        assert!(search(&d, "keeper").is_empty());
        assert_eq!(left_out(&d).waiting, 1);
    }
    put(&d.root, "a.epub", "not a book");
    catch_up(&d);
    assert_eq!((search(&d, "keeper").len(), left_out(&d).waiting), (1, 0), "the same content is not read again");
    put(&d.root, "a.epub", "another book");
    d.index.write(|index| index.refresh()).unwrap();
    assert_eq!(catch_up_documents(&d.index, &mut |_, _| false).unwrap(), CaughtUp::Stopped);
    assert!(search(&d, "keeper").is_empty(), "nor while it waits");
}

#[test]
fn what_cannot_be_read_is_said() {
    if !made::pdfium() {
        return;
    }
    let d = disk(&[("broken.epub", "not a book"), ("broken.pdf", "%PDF-1.4 no"), ("empty.pdf", "")]);
    put(&d.root, "scan.pdf", pdf(&[&[], &[]]));
    put(&d.root, "good.pdf", pdf(&[&["Found here"]]));
    d.index.write(|index| index.refresh()).unwrap();
    assert_eq!((left_out(&d).waiting, left_out(&d).refused()), (5, 0));
    catch_up(&d);
    let left = left_out(&d);
    assert_eq!(left.waiting, 0);
    assert_eq!(left.no_text, [path("scan.pdf")]);
    assert_eq!(left.damaged, [path("broken.epub"), path("broken.pdf"), path("empty.pdf")]);
    assert_eq!(catch_up(&d), 0, "they are not tried again");
    assert_eq!(unsearched(&d.index, &|p| p.name() == "scan.pdf").unwrap().refused(), 1, "only where one looks");
    let wanted = Wanted::new("found", FindOptions::default()).unwrap();
    let keep = |keep: bool| find_in_documents(&d.index, &wanted, &|_| keep, &AtomicBool::new(false)).unwrap().len();
    assert_eq!((keep(true), keep(false)), (1, 0));
}

#[test]
fn a_document_read_in_part_is_searched_and_said() {
    let d = disk(&[]);
    for name in ["sheet-missing.xlsx", "slide-missing.pptx"] {
        let from = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/fixtures/partial/");
        put(&d.root, name, fs::read(format!("{from}{name}")).unwrap());
    }
    catch_up(&d);
    let found: Vec<(String, Option<usize>)> =
        search(&d, "keeper of the lamp").into_iter().map(|(file, page, _)| (file, page)).collect();
    assert_eq!(found, [("sheet-missing.xlsx".to_string(), Some(1)), ("slide-missing.pptx".to_string(), Some(2))]);
    let left = left_out(&d);
    assert_eq!(left.partly, [path("sheet-missing.xlsx"), path("slide-missing.pptx")]);
    assert_eq!((left.waiting, left.refused()), (0, 0), "they are searched");
    assert_eq!(catch_up(&d), 0, "they are not tried again");
    let under = |p: &VaultPath| p.name() == "slide-missing.pptx";
    assert_eq!(unsearched(&d.index, &under).unwrap().partly.len(), 1, "only where one looks");
}

#[test]
fn a_wrong_extension_does_not_hide_the_right_one() {
    if !made::pdfium() {
        return;
    }
    let d = disk(&[]);
    for name in ["a.epub", "b.pdf"] {
        put(&d.root, name, pdf(&[&["Found here"]]));
    }
    catch_up(&d);
    assert_eq!((left_out(&d).damaged, search(&d, "found here").len()), (vec![path("a.epub")], 1));
}

#[test]
fn a_reading_cut_short_goes_on_from_there() {
    if !made::pdfium() {
        return;
    }
    let d = disk(&[]);
    let lines: Vec<String> = (1..=130).map(|n| format!("This is leaf {n} of it")).collect();
    let pages: Vec<[&str; 1]> = lines.iter().map(|line| [line.as_str()]).collect();
    let pages: Vec<&[&str]> = pages.iter().map(|page| &page[..]).collect();
    put(&d.root, "long.pdf", pdf(&pages));
    d.index.write(|index| index.refresh()).unwrap();
    let mut asked = 0;
    let done = catch_up_documents(&d.index, &mut |_, _| {
        asked += 1;
        asked < 2
    });
    assert_eq!(done.unwrap(), CaughtUp::Stopped);
    assert_eq!((search(&d, "leaf 50 of").len(), search(&d, "leaf 51 of").len()), (1, 0));
    assert_eq!(left_out(&d).waiting, 1);
    assert_eq!(catch_up(&d), 1);
    assert_eq!(search(&d, "leaf 51 of")[0].1, Some(51));
    assert_eq!(search(&d, "leaf 130 of")[0].1, Some(130));
    assert_eq!(search(&d, "this is leaf").len(), 130);
    assert_eq!(search(&d, "it this is").len(), 129, "over every page end");
}

#[test]
fn a_file_that_ends_the_program_is_not_read_for_ever() {
    if !made::pdfium() {
        return;
    }
    let d = disk(&[]);
    let bytes = pdf(&[&["Found here"]]);
    put(&d.root, "a.pdf", &bytes);
    d.index.write(|index| index.refresh()).unwrap();
    let file = d.index.read(|index| index.files()).remove(0);
    let mut store = Documents::open(&d.index.read(|index| index.file().to_path_buf())).unwrap();
    let content = store.place(&file, &format!("Pdf {}", library::roundtrip::sha256(&bytes))).unwrap();
    (0..5).for_each(|_| store.begin(content.id).unwrap());
    catch_up(&d);
    assert_eq!(store.files().unwrap()[0].1.reading, Reading::Damaged);
    assert_eq!(catch_up(&d), 0);
}

#[test]
fn another_program_that_reads_is_left_to_it() {
    let d = disk(&[("a.epub", "no book")]);
    let store = Documents::open(&d.index.read(|index| index.file().to_path_buf())).unwrap();
    let held = store.alone();
    assert_eq!(catch_up_documents(&d.index, &mut |_, _| true).unwrap(), CaughtUp::Elsewhere);
    drop(held);
    assert_eq!(catch_up_documents(&d.index, &mut |_, _| true).unwrap(), CaughtUp::Whole { changed: true });
}

#[test]
fn a_search_stops_when_told() {
    if !made::pdfium() {
        return;
    }
    let d = disk(&[]);
    put(&d.root, "a.pdf", pdf(&[&["Found here"]]));
    catch_up(&d);
    let (wanted, stop) = (Wanted::new("found", FindOptions::default()).unwrap(), AtomicBool::new(true));
    assert!(find_in_documents(&d.index, &wanted, &|_| true, &stop).unwrap().is_empty());
    stop.store(false, Ordering::Relaxed);
    assert_eq!(find_in_documents(&d.index, &wanted, &|_| true, &stop).unwrap().len(), 1);
}

#[test]
#[ignore = "a measure"]
fn a_large_library_is_searched_at_once() {
    assert!(made::pdfium());
    let d = disk(&[]);
    let words =
        ["keeper", "harbour", "covenant", "weather", "ledger", "sailor", "lantern", "grace", "island", "winter"];
    let mut seed = 3u64;
    let mut word = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        format!("{}{}", words[(seed >> 33) as usize % words.len()], (seed >> 40) % 300)
    };
    for n in 0..1_000 {
        let pages: Vec<Vec<String>> =
            (0..30).map(|_| (0..40).map(|_| (0..9).map(|_| word()).collect::<Vec<_>>().join(" ")).collect()).collect();
        let pages: Vec<Vec<&str>> = pages.iter().map(|page| page.iter().map(String::as_str).collect()).collect();
        put(&d.root, &format!("{n}.pdf"), pdf(&pages.iter().map(Vec::as_slice).collect::<Vec<_>>()));
    }
    put(&d.root, "last.pdf", pdf(&[&["The quokka is here"]]));
    let start = Instant::now();
    assert_eq!(catch_up(&d), 1_001);
    let base = d.index.read(|index| index.file().with_file_name("documents.sqlite"));
    eprintln!("read 30,000 pages in {:?}, {} MB", start.elapsed(), fs::metadata(base).unwrap().len() >> 20);
    let start = Instant::now();
    assert_eq!(catch_up(&d), 0);
    eprintln!("nothing new: {:?}", start.elapsed());
    for query in ["quokka is", "covenant17 grace", "absent entirely", "keeper", "e", "qu"] {
        let start = Instant::now();
        let found = search(&d, query).len();
        eprintln!("{query:?}: {found} in {:?}", start.elapsed());
        assert!(start.elapsed() < Duration::from_secs(2), "{query}");
    }
}
