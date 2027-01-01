//! PDFium's reading of the fixtures against PDF.js's, recorded in `<name>.input.json`, and of files that
//! are damaged, protected or very long.

mod common;

use std::time::{Duration, Instant};

use common::*;
use pdf::{PdfError, RawAnnotation};
use serde_json::Value;

fn recorded(name: &str) -> Value {
    serde_json::from_slice(&fixture(&format!("{name}.input.json"))).unwrap()
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect()
}

/// The box around each group of four corners: readers list them in any order.
fn boxes(quads: &[f64]) -> Vec<[f64; 4]> {
    let around = |q: &[f64]| {
        let side = |from: usize| (0..4).map(move |i| q[from + i * 2]);
        let (min, max) = (|a: f64, b: f64| a.min(b), |a: f64, b: f64| a.max(b));
        [side(0).reduce(min), side(1).reduce(min), side(0).reduce(max), side(1).reduce(max)].map(Option::unwrap)
    };
    quads.as_chunks::<8>().0.iter().map(|quad| around(quad)).collect()
}

fn close(a: &[f64], b: &[f64], by: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by)
}

#[test]
fn annotations_have_the_place_the_colour_and_the_note_pdfjs_gives() {
    if !pdfium() {
        return;
    }
    for name in FIXTURES {
        let (read, wanted) = (pdf::annotations(&fixture(&format!("{name}.pdf"))).unwrap(), recorded(name));
        let pages = wanted["pages"].as_array().unwrap();
        assert_eq!(read.page_count, pages.len(), "{name}");
        let with_some = pages.iter().filter(|p| !p["annotations"].as_array().unwrap().is_empty()).count();
        assert_eq!(read.pages.len(), with_some, "{name}");
        for page in &read.pages {
            // PDF.js lists pop-ups last; nobody reads them.
            let mut left_out = 0;
            let listed: Vec<&Value> = pages[page.number - 1]["annotations"].as_array().unwrap().iter().collect();
            let listed: Vec<&&Value> = listed.iter().filter(|a| a["subtype"] != "Popup").collect();
            let ours: Vec<&RawAnnotation> = page.annotations.iter().filter(|a| a.subtype != "Popup").collect();
            assert_eq!(ours.len(), listed.len(), "{name}, page {}", page.number);
            for (a, wanted) in ours.into_iter().zip(listed) {
                let at = format!("{name}, page {}, annotation {}", page.number, a.index);
                assert_eq!(wanted["subtype"], a.subtype, "{at}");
                assert_eq!(wanted["contentsObj"]["str"].as_str().unwrap_or(""), a.contents, "{at}");
                assert_eq!(wanted["inReplyTo"].is_string(), a.in_reply_to.is_some(), "{at}");
                assert_eq!(wanted["extra"]["author"].as_str().unwrap_or(""), a.author.as_deref().unwrap_or(""), "{at}");
                assert_eq!(wanted["extra"]["modificationDate"].as_str(), a.modified.as_deref(), "{at}");
                let (quads, wanted_quads) = (boxes(&a.quads.concat()), boxes(&floats(&wanted["quadPoints"])));
                assert!(close(&quads.concat(), &wanted_quads.concat(), 1e-3), "{at}");
                // PDF.js puts the box of the marks in place of the rectangle.
                assert!(!a.quads.is_empty() || close(&a.rect, &floats(&wanted["rect"]), 1e-3), "{at}");
                let color = a.color.map_or(Vec::new(), |c| c.map(f64::from).to_vec());
                // PDFium rounds a colour down.
                left_out += usize::from(!close(&color, &floats(&wanted["color"]), 1.));
            }
            // An empty colour and one in CMYK: PDFium gives no way to tell them.
            assert_eq!(left_out, if name == "extra-edge-cases" { 2 } else { 0 }, "{name}, page {}", page.number);
        }
    }
}

#[test]
fn text_is_cut_into_the_pieces_pdfjs_gives() {
    if !pdfium() {
        return;
    }
    for name in FIXTURES {
        let (read, wanted) = (pdf::first_pages(&fixture(&format!("{name}.pdf")), 99).unwrap(), recorded(name));
        for (n, (items, page)) in read.pages.iter().zip(wanted["pages"].as_array().unwrap()).enumerate() {
            let ours: Vec<_> = items.iter().map(|i| (i.text.as_str(), i.ends_line)).collect();
            let theirs = page["items"].as_array().unwrap();
            let listed: Vec<_> =
                theirs.iter().map(|i| (i["str"].as_str().unwrap(), i["hasEOL"].as_bool().unwrap())).collect();
            assert_eq!(ours, listed, "{name}, page {}", n + 1);
            for (item, wanted) in items.iter().zip(theirs).filter(|(item, _)| !item.text.trim().is_empty()) {
                assert!(close(&item.transform, &floats(&wanted["transform"]), 0.01), "{name}: {}", item.text);
                assert!((item.width - wanted["width"].as_f64().unwrap()).abs() < 0.5, "{name}: {}", item.text);
            }
        }
    }
}

#[test]
fn pages_have_their_labels_and_the_document_its_information() {
    if !pdfium() {
        return;
    }
    let notes = || vec![annot("Text", [10., 10., 30., 30.])];
    let page = |t| PageOf { text: vec![text(72., 700., t)], annots: notes() };
    let info = &[("Title", " The Ways "), ("Author", "Zoë Ács"), ("Creator", ""), ("CreationDate", "D:20261120190433")];
    let options = Options { roman: Some(2), info, ..Options::default() };
    let bytes = build_pdf(&[page("a"), page("b"), page("c")], &options);
    let read = pdf::annotations(&bytes).unwrap();
    let labels: Vec<_> = read.pages.iter().map(|p| (p.number, p.label.as_deref())).collect();
    assert_eq!(labels, [(1, Some("i")), (2, Some("ii")), (3, Some("1"))]);
    let info = pdf::info(&bytes).unwrap();
    assert_eq!((info.title.as_deref(), info.author.as_deref()), (Some("The Ways"), Some("Zoë Ács")));
    assert_eq!((info.creator, info.created.as_deref()), (None, Some("D:20261120190433")));
    assert_eq!((info.page_count, info.encrypted), (3, false));
    let plain = pdf::annotations(&build_pdf(&[page("a")], &Options::default())).unwrap();
    assert_eq!(plain.pages[0].label, None);
}

#[test]
fn a_page_without_annotations_is_not_listed() {
    if !pdfium() {
        return;
    }
    let link = PageOf { text: vec![text(72., 700., "Linked")], annots: vec![annot("Link", [0., 0., 50., 50.])] };
    let bytes = build_pdf(&[PageOf::default(), link], &Options::default());
    let read = pdf::annotations(&bytes).unwrap();
    assert_eq!((read.page_count, read.pages.len(), read.pages[0].number), (2, 1, 2));
    assert!(read.pages[0].items.is_empty(), "nobody reads the text under a link");
}

#[test]
fn corrupt_pdf_is_an_error_not_a_panic() {
    if !pdfium() {
        return;
    }
    let mut seed = 7u32;
    let mut noise = b"%PDF-1.7\n".to_vec();
    noise.extend((0..20_000).map(|_| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    }));
    for bytes in [&noise[..], b"", b"not a pdf", b"%PDF-1.7", b"%PDF-1.7\n1 0 obj\n<<"] {
        assert_eq!(pdf::annotations(bytes), Err(PdfError::Corrupt));
        assert_eq!(pdf::first_pages(bytes, 3), Err(PdfError::Corrupt));
        assert_eq!(pdf::info(bytes), Err(PdfError::Corrupt));
    }
    // Cut anywhere, a real file is read or refused: which, does not matter here.
    let whole = fixture("mimic-notes-colours-page-break.pdf");
    for length in (0..whole.len()).step_by(97) {
        let _ = pdf::annotations(&whole[..length]);
    }
    assert_eq!(pdf::annotations(&whole).unwrap().page_count, 2, "and the next read is not disturbed");
}

#[test]
fn encrypted_pdf_reports_encrypted() {
    if !pdfium() {
        return;
    }
    let key = "00".repeat(32);
    let id = "11".repeat(16);
    let trailer = format!("/Encrypt << /Filter /Standard /V 1 /R 2 /O <{key}> /U <{key}> /P -4 >> /ID [<{id}> <{id}>]");
    let page = PageOf { text: vec![text(72., 700., "Secret")], ..PageOf::default() };
    let locked = build_pdf(&[page], &Options { trailer: &trailer, ..Options::default() });
    assert_eq!(pdf::annotations(&locked), Err(PdfError::Encrypted));
    assert_eq!(pdf::first_pages(&locked, 3), Err(PdfError::Encrypted));
    assert_eq!(pdf::info(&locked), Err(PdfError::Encrypted));
    // Protected against changes only: it opens without a password, as in any reader.
    let open = pdf::first_pages(&fixture("owner-password.pdf"), 1).unwrap();
    assert!(open.info.encrypted);
    assert_eq!(open.pages[0][0].text, "Read me, do not print me.");
}

#[test]
fn huge_pdf_reads_first_pages_only() {
    if !pdfium() {
        return;
    }
    let lines: Vec<String> = (0..40).map(|i| format!("Line {i} of a page that is as long as many others.")).collect();
    let line = |(i, t)| text(72., 740. - 16. * i as f64, t);
    let page = PageOf { text: lines.iter().map(String::as_str).enumerate().map(line).collect(), ..PageOf::default() };
    let bytes = build_pdf(&vec![page; 3000], &Options::default());
    let start = Instant::now();
    let read = pdf::first_pages(&bytes, 3).unwrap();
    let took = start.elapsed();
    assert_eq!((read.info.page_count, read.pages.len()), (3000, 3));
    assert!(read.pages[2][0].text.starts_with("Line 0 of a page"));
    assert!(took < Duration::from_millis(500), "{took:?}");
}

#[test]
fn several_threads_take_turns() {
    if !pdfium() {
        return;
    }
    let bytes = fixture("mimic-notes-colours-page-break.pdf");
    let alone = pdf::first_pages(&bytes, 9).unwrap();
    let texts = |o: &pdf::Opening| o.pages.concat().into_iter().map(|i| i.text).collect::<Vec<_>>();
    std::thread::scope(|s| {
        let reads: Vec<_> = (0..4).map(|_| s.spawn(|| pdf::first_pages(&bytes, 9).unwrap())).collect();
        for read in reads {
            assert_eq!(texts(&read.join().unwrap()), texts(&alone));
        }
    });
}

/// The text to search in: the pages asked for, a line for each line, a word cut by a hyphen still cut by it.
#[test]
fn the_pages_are_read_as_text() {
    if !pdfium() {
        return;
    }
    let page = |lines: &[&'static str]| PageOf {
        text: lines.iter().enumerate().map(|(i, line)| text(72., 700. - 14. * i as f64, line)).collect(),
        annots: vec![],
    };
    let bytes = build_pdf(
        &[page(&["The keeper counts the inter-", "views of the ships."]), page(&[]), page(&["A third page."])],
        &Options::default(),
    );
    let read = pdf::pages_text(&bytes, 0, 10).unwrap();
    assert_eq!(read.page_count, 3);
    let lines: Vec<Vec<&str>> = read.pages.iter().map(|text| text.lines().collect()).collect();
    assert_eq!(lines, [vec!["The keeper counts the inter-", "views of the ships."], vec![], vec!["A third page."]]);
    assert!(read.pages.iter().all(|text| !text.contains('\r')));
    assert_eq!(pdf::pages_text(&bytes, 2, 1).unwrap().pages, read.pages[2..]);
    assert_eq!(pdf::pages_text(&bytes, 3, usize::MAX).unwrap(), pdf::PagesText { page_count: 3, pages: vec![] });
    assert_eq!(pdf::pages_text(b"%PDF-1.4 nothing", 0, 1), Err(pdf::PdfError::Corrupt));
}
