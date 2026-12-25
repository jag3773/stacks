//! Two programs on one vault at the same time: two copies of the app, the app and the agent server, or
//! another editor.

use std::process::{Child, Command, Stdio};

use library::{
    automatic::Mode,
    traits::{LibraryError, VaultAccess},
};

use super::{
    journeys::{crossref, paper},
    *,
};

/// The work of a child, its name, its vault and its cache: the child is this very test, run again.
const JOB: &str = "STACKS_HOST_SECOND";

/// Runs a work in two processes at once, `a` and `b`, over one vault and one index.
#[track_caller]
fn two(job: &str, d: &Disk) {
    let start = |name: &str| -> Child {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "two_programs::the_child", "--nocapture"])
            .env(JOB, format!("{job}|{name}|{}|{}", d.root.display(), d._cache.display()))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    for child in ["a", "b"].map(start) {
        let done = child.wait_with_output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }
}

#[test]
fn two_programs_write_and_rename_in_one_vault() {
    let notes: Vec<(String, String)> =
        (0..40).map(|n| (format!("n{n}.md"), format!("[[n{}]]\n", (n + 1) % 40))).collect();
    let d = disk(&notes.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>());
    two("rename", &d);
    for n in 0..40 {
        assert_eq!(d.text(&format!("Refs/m{n}.md")), format!("[[m{}]]\n", (n + 1) % 40), "{n}");
    }
    assert_eq!(d.names().len(), 40 + 2 * 60);
}

#[test]
fn an_inbox_two_programs_file_makes_each_source_once() {
    if !made::pdfium() {
        return;
    }
    let d = disk(&[]);
    for n in 0..8 {
        let title = format!("Report number {n}");
        let page = made::PageOf { text: vec![made::text(72., 700., &title)], annots: vec![] };
        let info: &[_] = &[("Title", title.as_str()), ("Author", "A. Writer")];
        let bytes = made::build_pdf(&[page], &made::Options { info, ..Default::default() });
        put(&d.root, &format!("Inbox/scan {n}.pdf"), bytes);
    }
    put(&d.root, "Inbox/quiet.pdf", paper(false));
    two("inbox", &d);
    let files = d.visible();
    let names: Vec<_> = files.keys().collect();
    let pdfs: Vec<_> = files.iter().filter(|(name, _)| name.ends_with(".pdf")).map(|(_, bytes)| bytes).collect();
    assert_eq!(pdfs.len(), 9, "{names:?}");
    assert!((0..9).all(|n| !pdfs[n + 1..].contains(&pdfs[n])), "one twice: {names:?}");
    let notes: Vec<_> = files.iter().filter(|(name, _)| name.ends_with(".md")).collect();
    assert_eq!(notes.len(), 9, "{names:?}");
    for (name, text) in notes {
        let text = String::from_utf8_lossy(text);
        let pdf = text.lines().find(|line| line.ends_with(".pdf]]\"")).and_then(|line| line.split("[[").nth(1));
        let pdf = pdf.unwrap_or_default().trim_end_matches("]]\"");
        assert!(files.contains_key(&format!("References/attachments/{pdf}")), "{name}: {text}\n{names:?}");
    }
}

/// Each notes what it sent to the tablet: a record lost, what was read there would not come back.
#[test]
fn a_setting_each_program_changes_is_kept() {
    let d = disk(&[]);
    two("settings", &d);
    let shelf = d.shelf(&server::empty());
    let sent = &shelf.library.settings().tablet_sent;
    let missing: Vec<_> = (0..60)
        .flat_map(|n| [format!("a{n}.pdf"), format!("b{n}.pdf")])
        .filter(|name| !sent.contains_key(name))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

/// Two programs add a line to one note, again and again: all the lines are there.
#[test]
fn a_note_two_programs_edit_keeps_every_edit() {
    let d = disk(&[("a.md", "start\n")]);
    two("lines", &d);
    let text = d.text("a.md");
    let missing: Vec<_> = (0..300)
        .flat_map(|n| [format!("a{n}"), format!("b{n}")])
        .filter(|line| !text.lines().any(|l| l == line))
        .collect();
    assert!(missing.is_empty(), "{} lost: {missing:?}", missing.len());
}

/// Another editor, which knows nothing of our locks, saves the note while the app edits it. After each of its
/// saves, the note is what it wrote, or what the app made of that.
#[test]
fn what_another_editor_saves_is_never_written_over() {
    let d = disk(&[("a.md", "0\n")]);
    let done = std::sync::atomic::AtomicBool::new(false);
    let lost: Vec<u32> = std::thread::scope(|threads| {
        threads.spawn(|| {
            let vault = d.vault();
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                let was = vault.read(&path("a.md")).unwrap();
                let first = was.lines().next().unwrap();
                match vault.replace(&path("a.md"), was.as_bytes(), format!("{first}\nours\n").as_bytes()) {
                    Err(LibraryError::Changed(_)) => {}
                    done => done.unwrap(),
                }
            }
        });
        let save = |n: &u32| {
            let (note, staged) = (d.root.join("a.md"), d.root.join("other.tmp"));
            fs::write(&staged, format!("{n}\n")).unwrap();
            fs::rename(&staged, &note).unwrap();
            let kept = || fs::read_to_string(&note).unwrap().lines().next() == Some(&n.to_string());
            // What the app was writing meanwhile is mostly written by then.
            std::thread::sleep(std::time::Duration::from_micros(700));
            // While the app gives it back, what it wrote shows for a moment, longer on a busy machine. A save that
            // is lost never comes back.
            let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while !kept() && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            !kept()
        };
        let lost = (1..SAVES).filter(save).collect();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        lost
    });
    assert!(lost.is_empty(), "{} of {SAVES} lost", lost.len());
}

const SAVES: u32 = 3000;

#[test]
fn the_child() {
    let Ok(job) = std::env::var(JOB) else { return };
    let [job, me, root, cache] = &job.split('|').collect::<Vec<_>>()[..] else { panic!("{job}") };
    let index = Arc::new(VaultIndex::open_in(Path::new(root), Path::new(cache)).unwrap());
    index.catch_up().unwrap();
    let vault = IndexedVault::new(index.clone());
    let server = crossref();
    let shelf = Shelf::with_network(index, server.network()).unwrap();
    match *job {
        "rename" => {
            for n in (0..40).filter(|n| (n % 2 == 0) == (*me == "a")) {
                vault.rename_and_relink(&path(&format!("n{n}.md")), &path(&format!("Refs/m{n}.md"))).unwrap();
                for i in 0..3 {
                    let new = path(&format!("new/{n}-{i}.md"));
                    vault.create(&new, b"---\nyear: 1\n---\n").unwrap();
                    assert_eq!(shelf.index().read(|index| index.properties(&new)).len(), 1, "the index knows it");
                }
            }
        }
        "inbox" => {
            made::pdfium();
            let mut failed = Vec::new();
            let each = |file: &VaultPath, done: &Result<_, LibraryError>| {
                failed.extend(done.as_ref().err().map(|e| format!("{file}: {e}")));
            };
            block_on(shelf.inbox.process_all(Mode::Asked, each)).unwrap();
            assert!(failed.is_empty(), "{failed:?}");
        }
        "settings" => {
            for n in 0..60 {
                let name = format!("{me}{n}.pdf");
                block_on(async {
                    let turn = shelf.library.exclusive().await?;
                    turn.change_settings(|s| _ = s.tablet_sent.insert(name.clone(), Default::default()))
                })
                .unwrap();
            }
        }
        "lines" => {
            for n in 0..300 {
                loop {
                    let was = vault.read(&path("a.md")).unwrap();
                    let new = format!("{was}{me}{n}\n");
                    match vault.replace(&path("a.md"), was.as_bytes(), new.as_bytes()) {
                        Err(LibraryError::Changed(_)) => {}
                        done => break done.unwrap(),
                    }
                }
            }
        }
        other => panic!("{other}"),
    }
}
