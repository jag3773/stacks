//! Files dropped in the inbox, one of each kind: they are filed by themselves with their source, and what no service
//! knows is entered by hand.

use super::super::library::{Cx, WORK, ask, by_itself, made, paper, press_button, server, settings, until};
use super::*;
use crate::views::library::{inbox::InboxList, new_reference::NewReference};

fn fixture(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/library/tests/fixtures/formats");
    fs::read(folder.join(name)).unwrap()
}

/// The names in a folder of the vault, in order.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    if !made::pdfium() {
        return;
    }
    let server = server::serve(|path| {
        let path = path.to_lowercase();
        if path.starts_with("api.crossref.org/works/10.1234%2fe2e.water") {
            return server::json(
                r#"{"message": {"type": "report", "title": ["Water Points in the Upper Valley"],
                "author": [{"given": "Grace", "family": "Mbeki"}], "issued": {"date-parts": [[2024]]},
                "DOI": "10.1234/e2e.water"}}"#,
            );
        }
        if path.starts_with("api.crossref.org/works/10.5555%2fquiet") {
            server::json(WORK)
        } else {
            server::not_found()
        }
    });
    // The notes other chapters made do not count.
    fs::remove_dir_all(root.join("References")).ok();
    j.settle(cx);
    ask(shell, &server, cx);
    let (inbox, attached) = (root.join("Inbox"), root.join("References/attachments"));
    fs::create_dir_all(&inbox).unwrap();
    let dropped = [
        ("rapport final v2.docx", fixture("water-report.docx"), "mbeki"),
        ("livre.epub", fixture("orchard.epub"), "okaforQuietOrchard2019"),
        ("kindle.azw3", fixture("harbour-lights.azw3"), "Harbour"),
        ("article.pdf", paper(true), "quistQuietHarbours2020"),
    ];
    for (name, bytes, _) in &dropped {
        fs::write(inbox.join(name), bytes).unwrap();
    }
    by_itself("all four filed", cx, |_| names(&inbox).is_empty());
    let (notes, files) = (names(&root.join("References")), names(&attached));
    for (name, bytes, source) in &dropped {
        assert!(notes.iter().any(|note| note.contains(source) && note.ends_with(".md")), "{name}: {notes:?}");
        // The file itself is untouched, beside the others.
        assert!(files.iter().any(|file| fs::read(attached.join(file)).unwrap() == *bytes), "{name}: {files:?}");
    }
    assert_eq!((notes.len(), files.len()), (5, 4), "{notes:?} {files:?}");
    let quiet = fs::read_to_string(root.join("References/quistQuietHarbours2020.md")).unwrap();
    assert!(quiet.contains("[[quistQuietHarbours2020.pdf]]") && quiet.contains("doi: 10.5555/quiet"), "{quiet}");

    // Left to the user by the settings: the file waits.
    settings(root, r#"{"processInboxAutomatically": false}"#, cx);
    fs::write(inbox.join("scan.pdf"), made::build_pdf(&[made::PageOf::default()], &made::Options::default())).unwrap();
    for _ in 0..5 {
        j.settle(cx);
    }
    assert_eq!(names(&inbox), ["scan.pdf"]);
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    let list = shell.read_with(cx, |s, _| s.dialog_of::<InboxList>()).unwrap();
    assert!(list.read_with(cx, |list, _| list.items().len() == 1));
    // By hand: the title begins with the name of the file, and the file goes with the source.
    // The third button, after « Fermer » and « Ouvrir ».
    press_button(3, cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<NewReference>().is_some()));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Ports numérisés");
    cx.simulate_keystrokes("secondary-enter");
    until("filed by hand", cx, |_| names(&inbox).is_empty());
    let note = names(&root.join("References")).into_iter().find(|note| note.contains("orts")).expect("its note");
    let text = fs::read_to_string(root.join("References").join(&note)).unwrap();
    assert!(text.contains("Ports numérisés") && text.contains(".pdf]]"), "{text}");
    assert_eq!(names(&attached).len(), 5);
    until("shown", cx, |cx| shell.read_with(cx, |s, _| s.pane().path == Some(root.join("References").join(&note))));

    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    // The next chapters find the vault as it was.
    fs::remove_dir_all(root.join("References")).unwrap();
    fs::remove_file(root.join(::library::settings::SETTINGS_PATH)).unwrap();
    j.settle(cx);
}
