use super::*;
use crate::views::library::{ask::Ask, dialog::Step, find_pdf::FindPdf, report::ReportView};

const NOTE: &str = "References/a.md";
const PDF: &str = "References/attachments/a.pdf";

fn source(root: &Path, shell: &Entity<Shell>, pdf: Option<Vec<u8>>, cx: &mut Cx) {
    let attached = if pdf.is_some() { "attachments: [\"[[a.pdf]]\"]\n" } else { "" };
    write(root, NOTE, &format!("---\ncitekey: a\ndoi: 10.5555/quiet\n{attached}---\nMine.\n"));
    if let Some(pdf) = pdf {
        fs::create_dir_all(root.join("References/attachments")).unwrap();
        fs::write(root.join(PDF), pdf).unwrap();
    }
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join(NOTE), window, cx));
    settle(cx);
}

fn act(shell: &Entity<Shell>, cx: &mut Cx, act: fn(&mut Shell, &mut Window, &mut Context<Shell>)) {
    shell.update_in(cx, act);
    settle(cx);
}

fn note(root: &Path) -> String {
    fs::read_to_string(root.join(NOTE)).unwrap()
}

#[gpui::test]
fn a_command_on_a_source_asks_for_one(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "pdf-none");
    write(&root, "Note.md", "# Note\n");
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Note.md"), window, cx));
    settle(cx);
    for command in [Shell::find_pdf, Shell::extract_note, Shell::send_to_tablet] {
        shell.update(cx, |s, _| s.toasts.clear());
        act(&shell, cx, command);
        assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Open a reference note first")));
    }
}

#[gpui::test]
fn a_pdf_is_found_and_attached(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "pdf-find");
    let pdf = String::from_utf8(paper(false)).expect("made of plain text");
    let served = pdf.clone();
    let server = server::serve(move |path| {
        if path.starts_with("api.unpaywall.org") {
            return server::json(
                r#"{"is_oa": true, "best_oa_location": {"url_for_pdf": "https://fake.example/a.pdf", "host_type": "publisher"},
                "oa_locations": [{"url_for_pdf": "https://fake.example/a.pdf", "host_type": "publisher"},
                {"url_for_pdf": "https://true.example/a.pdf", "host_type": "repository"}]}"#,
            );
        }
        match path {
            "true.example/a.pdf" => Some((200, "application/pdf", served.clone())),
            "fake.example/a.pdf" => Some((200, "text/html", "<html>Pay up</html>".into())),
            _ => server::not_found(),
        }
    });
    settings(&root, r#"{"crossrefMailto": "me@example.org"}"#, cx);
    source(&root, &shell, None, cx);
    ask(&shell, &server, cx);
    act(&shell, cx, Shell::find_pdf);
    let view = shell.read_with(cx, |s, _| s.dialog_of::<FindPdf>()).unwrap();
    let step = |cx: &mut Cx| view.read_with(cx, |view, _| view.step.clone());
    until("the places", cx, |cx| step(cx) == Step::Ready);
    assert_eq!(view.read_with(cx, |view, _| view.offer.as_ref().unwrap().search.candidates.len()), 2);
    assert!(!server.asked().iter().any(|path| path.ends_with("a.pdf")), "nothing is downloaded yet");
    cx.simulate_keystrokes("enter");
    until("refused", cx, |cx| matches!(step(cx), Step::Failed(_)));
    assert!(!root.join(PDF).exists() && !note(&root).contains("attachments"));
    cx.simulate_keystrokes("down enter");
    until("attached", cx, |cx| shell.read_with(cx, |s, _| s.dialog.is_none()));
    assert_eq!(fs::read(root.join(PDF)).unwrap(), pdf.as_bytes());
    assert!(note(&root).contains("[[a.pdf]]") && note(&root).ends_with("Mine.\n"));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "a.pdf attached to a")));
}

#[gpui::test]
fn highlights_go_in_the_note(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "pdf-extract");
    source(&root, &shell, Some(paper(true)), cx);
    ask(&shell, &server::empty(), cx);
    act(&shell, cx, Shell::extract_note);
    until("read", cx, |_| note(&root).contains("quick brown"));
    let text = note(&root);
    assert!(text.contains("Mine.\n"));
    act(&shell, cx, Shell::extract_note);
    until("read again", cx, |cx| shell.read_with(cx, |s, _| !s.library_may_rename()));
    assert_eq!(note(&root), text);
    let sources = vec![store::VaultPath::new(NOTE).unwrap(), store::VaultPath::new("References/none.md").unwrap()];
    write(&root, "References/none.md", "---\ncitekey: none\n---\n");
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.extract_notes(sources, window, cx));
    until("a report", cx, |cx| shell.read_with(cx, |s, _| s.dialog_of::<ReportView>().is_some()));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "1 PDF read of 2")), "not all: no green check");
}

#[gpui::test]
fn no_pdf_read_is_a_failure(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "pdf-none-read");
    source(&root, &shell, None, cx);
    write(&root, "References/none.md", "---\ncitekey: none\n---\n");
    watch(cx);
    let at = |name: &str| store::VaultPath::new(name).unwrap();
    let two = vec![at(NOTE), at("References/none.md")];
    shell.update_in(cx, |s, window, cx| s.extract_notes(two, window, cx));
    until("a report", cx, |cx| shell.read_with(cx, |s, _| s.dialog_of::<ReportView>().is_some()));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "0 PDFs read of 2")));
    shell.update(cx, |s, _| s.toasts.clear());
    shell.update_in(cx, |s, window, cx| s.extract_notes(vec![at(NOTE)], window, cx));
    until("the end", cx, |cx| shell.read_with(cx, |s, _| s.toasts.iter().any(|toast| toast.job.is_none())));
    let tones: Vec<_> = shell.read_with(cx, |s, _| s.toasts.iter().map(|toast| toast.tone).collect());
    assert_eq!(tones, [Tone::Failed]);
}

#[gpui::test]
fn a_completed_source_is_taken_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "pdf-complete");
    settings(&root, r#"{"app": {"automations": false}}"#, cx);
    let server = crossref();
    ask(&shell, &server, cx);
    write(&root, "References/x.md", "---\ndoi: 10.5555/quiet\n---\nMine.\n");
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("References/x.md"), window, cx));
    settle(cx);
    act(&shell, cx, Shell::complete_note);
    message(&shell, Tone::Done, "quistQuietHarbours2020", cx);
    assert!(!root.join("References/x.md").exists());
    click("toast-undo", cx);
    message(&shell, Tone::Done, "Undone", cx);
    assert_eq!(fs::read_to_string(root.join("References/x.md")).unwrap(), "---\ndoi: 10.5555/quiet\n---\nMine.\n");
}

#[cfg(unix)]
#[gpui::test]
fn a_command_of_the_vault_needs_a_yes(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "pdf-command");
    let ran = root.join("café");
    let command = format!("touch '{}' && cp {{in}} {{out}}", ran.display());
    settings(&root, &format!(r#"{{"preExtractionCommand": "{command}", "extractOnPdfSave": true}}"#), cx);
    source(&root, &shell, Some(paper(false)), cx);
    ask(&shell, &server::empty(), cx);
    pass(1000, cx);
    fs::write(root.join(PDF), paper(true)).unwrap();
    by_itself("offered", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Failed, "run a command on them")));
    assert!(!ran.exists() && !note(&root).contains("quick brown"));
    act(&shell, cx, Shell::extract_note);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_some()));
    cx.simulate_keystrokes("escape");
    for _ in 0..5 {
        pass(1000, cx);
    }
    assert!(!ran.exists());
    act(&shell, cx, Shell::extract_note);
    press_button(2, cx);
    until("read", cx, |_| note(&root).contains("quick brown"));
    assert!(ran.exists());
    fs::remove_file(&ran).unwrap();
    fs::write(root.join(NOTE), "---\ncitekey: a\nattachments: [\"[[a.pdf]]\"]\n---\n").unwrap();
    for _ in 0..5 {
        pass(1000, cx);
    }
    let mut again = paper(true);
    again.extend(b"\n% saved again\n");
    fs::write(root.join(PDF), again).unwrap();
    by_itself("read by itself", cx, |_| ran.exists() && note(&root).contains("quick brown"));
    fs::remove_file(&ran).unwrap();
    for _ in 0..10 {
        pass(1000, cx);
    }
    assert!(!ran.exists(), "it runs once for one saving");
}
