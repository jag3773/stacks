//! Escape leaves every dialog of the library, whatever it waits for, and an answer that comes late closes no other.

use super::undo::hold;
use super::*;
use crate::views::library::{add::Add, dialog::Step, find_pdf::FindPdf, merge::Merge, new_reference::NewReference};
use ::library::duplicates::DuplicateGroup;
use store::VaultPath;

fn none(shell: &Entity<Shell>, cx: &mut Cx) -> bool {
    settle(cx);
    shell.read_with(cx, |s, _| s.dialog.is_none())
}

/// An import has the library for minutes: whoever files a source meanwhile goes on with something else.
#[gpui::test]
fn a_source_that_waits_for_the_library_lets_go(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leave-add");
    let server = crossref();
    ask(&shell, &server, cx);
    let held = hold(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.new_reference("Ports calmes", "", window, cx));
    settle(cx);
    let form = shell.read_with(cx, |s, _| s.dialog_of::<NewReference>()).unwrap();
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(form.read_with(cx, |form, _| matches!(form.step, Step::Running(_))));
    cx.simulate_keystrokes("escape");
    assert!(none(&shell, cx));
    // Another dialog, of the same kind: the first answer leaves it alone, and the page too.
    drop(form);
    shell.update_in(cx, |s, window, cx| s.new_reference("Autre chose", "", window, cx));
    settle(cx);
    let page = shell.read_with(cx, |s, _| s.pane().path.clone());
    held.send(()).unwrap();
    message(&shell, Tone::Done, "Ajoutée", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<NewReference>().is_some()));
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), page);
    assert_eq!(files(&root.join("References")).len(), 1);
}

#[gpui::test]
fn a_source_looked_up_lets_go_too(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "leave-look");
    let server = crossref();
    ask(&shell, &server, cx);
    shell.update_in(cx, |s, window, cx| s.add_source(window, cx));
    settle(cx);
    cx.simulate_input("10.5555/quiet");
    cx.simulate_keystrokes("enter");
    until("found", cx, |cx| cx.debug_bounds("add-found").is_some());
    let _held = hold(&shell, cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    let add = shell.read_with(cx, |s, _| s.dialog_of::<Add>()).unwrap();
    assert!(add.read_with(cx, |add, _| matches!(add.step, Step::Running(_))));
    cx.simulate_keystrokes("escape");
    assert!(none(&shell, cx));
}

/// A merge that waits for its turn is given up; nothing is merged later behind the user's back.
#[gpui::test]
fn a_merge_that_waits_is_given_up(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leave-merge");
    for name in ["un", "deux"] {
        write(&root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\ntitle: T\n---\n"));
    }
    watch(cx);
    let held = hold(&shell, cx);
    let paths = ["deux", "un"].map(|name| VaultPath::new(&format!("References/{name}.md")).unwrap()).to_vec();
    let group = DuplicateGroup { paths, pairs: Vec::new() };
    shell.update_in(cx, |s, window, cx| s.merge_group(group, false, window, cx));
    // Neither is named after its citekey more than the other: one is chosen.
    click("merge-keep-0", cx);
    until("compared", cx, |cx| {
        shell.read_with(cx, |s, cx| s.dialog_of::<Merge>().is_some_and(|m| m.read(cx).step == Step::Ready))
    });
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(!none(&shell, cx));
    cx.simulate_keystrokes("escape");
    assert!(none(&shell, cx));
    held.send(()).unwrap();
    settle(cx);
    assert_eq!(files(&root.join("References")).len(), 2);
}

/// A PDF that comes after its dialog was closed is attached, and the dialog about another source stays.
#[gpui::test]
fn a_late_pdf_closes_no_other_dialog(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leave-pdf");
    let pdf = String::from_utf8(paper(false)).unwrap();
    let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let go = ready.clone();
    let server = server::serve(move |path| {
        if path.starts_with("api.unpaywall.org") {
            return server::json(r#"{"best_oa_location": {"url_for_pdf": "https://vrai.example/a.pdf"}}"#);
        }
        if path != "vrai.example/a.pdf" {
            return server::not_found();
        }
        while !go.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Some((200, "application/pdf", pdf.clone()))
    });
    settings(&root, r#"{"crossrefMailto": "moi@exemple.org"}"#, cx);
    for (name, doi) in [("a", "quiet"), ("b", "autre")] {
        write(&root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\ndoi: 10.5555/{doi}\n---\n"));
    }
    watch(cx);
    ask(&shell, &server, cx);
    let find = |name: &str, cx: &mut Cx| {
        let note = VaultPath::new(&format!("References/{name}.md")).unwrap();
        shell.update_in(cx, |s, window, cx| s.find_pdf_of(note, window, cx));
        until("found", cx, |cx| {
            shell.read_with(cx, |s, cx| s.dialog_of::<FindPdf>().is_some_and(|v| v.read(cx).step == Step::Ready))
        });
    };
    find("a", cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_keystrokes("escape");
    assert!(none(&shell, cx));
    find("b", cx);
    ready.store(true, std::sync::atomic::Ordering::SeqCst);
    message(&shell, Tone::Done, "a.pdf joint à a", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<FindPdf>().is_some()), "the other dialog stays");
}
