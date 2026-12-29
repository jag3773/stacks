//! Two programs on one vault at the same time: two copies of the app, or the app and the agent server.

use std::process::{Child, Command, Stdio};

use library::{
    automatic::Mode,
    maintenance::duplicate_groups,
    merge::{merge, plan_merge},
    settings::ImportChoices,
    traits::{LibraryError, VaultAccess},
};

use super::{
    journeys::{crossref, paper},
    *,
};

/// The work of a child, its name, its vault and its cache: the child is this very test, run again.
const JOB: &str = "STACKS_HOST_SECOND";

/// Starts a work, its name being `name`.
pub fn start(job: &str, name: &str, d: &Disk, out: Stdio) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "two_programs::the_child", "--nocapture"])
        .env(JOB, format!("{job}|{name}|{}|{}", d.root.display(), d._cache.display()))
        .stdout(out)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Runs a work in two processes at once, `a` and `b`, over one vault and one index.
#[track_caller]
fn two(job: &str, d: &Disk) {
    for child in ["a", "b"].map(|name| start(job, name, d, Stdio::null())) {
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

/// The same merge asked of the app and of the agent server: one does it, or each a part, and a third ends it.
#[test]
fn a_merge_two_programs_do_at_once_is_whole() {
    let drafts: Vec<(String, String)> =
        (0..25).map(|n| (format!("Drafts/d{n}.md"), format!("[[b]] and [[b#T|t]] {n}\r\n"))).collect();
    let mut files: Vec<(&str, &str)> = drafts.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    files.push(("References/a.md", "---\ncitekey: a\ndoi: 10.1000/x\n---\n# T\n\nKept.\n"));
    files.push(("References/b.md", "---\ncitekey: b\ndoi: 10.1000/x\npublisher: P\n---\n# T\n\nOnly here.\n"));
    let alone = disk(&files);
    merge_all(&alone.shelf(&server::empty()));
    for round in 0..8 {
        let d = disk(&files);
        two("merge", &d);
        merge_all(&d.shelf(&server::empty()));
        assert_eq!(d.visible(), alone.visible(), "round {round}");
        assert!(d.names().iter().any(|name| name.starts_with(".trash/")), "round {round}");
    }
}

/// Merges what is left to merge. Another program may have done it meanwhile, which is said and harms nothing.
fn merge_all(shelf: &Shelf) {
    for group in duplicate_groups(&shelf.library).unwrap() {
        let Ok(plan) = plan_merge(&shelf.library, &group.paths[0], &group.paths[1]) else { continue };
        println!("{:?}", block_on(async { merge(&shelf.library.exclusive().await.unwrap(), &[plan]) }));
    }
}

/// The same file imported by two programs at once: what the user wrote is there once, and so is each new source.
#[test]
fn an_import_two_programs_do_at_once_loses_nothing() {
    let mut files = Vec::new();
    let mut records = Vec::new();
    for n in 0..12 {
        files.push((
            format!("References/old {n}.md"),
            format!("---\ndoi: 10.1000/{n}\n---\nMine {n}, see [[old {}]].\n", (n + 1) % 12),
        ));
        records.push(format!(r#"{{"id": "key{n}", "type": "book", "title": "Title {n}", "DOI": "10.1000/{n}"}}"#));
        records.push(format!(r#"{{"id": "new{n}", "type": "book", "title": "New {n}", "DOI": "10.2000/{n}"}}"#));
    }
    files.push(("library.json".into(), format!("[{}]", records.join(","))));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    for round in 0..4 {
        let d = disk(&files);
        two("import", &d);
        d.index.catch_up().unwrap();
        let visible = d.visible();
        let all: Vec<String> = visible.values().map(|text| String::from_utf8_lossy(text).into_owned()).collect();
        for n in 0..12 {
            let with = |what: String| all.iter().filter(|text| text.contains(&what)).count();
            let count = (
                with(format!("Mine {n}, see")),
                with(format!("doi: 10.1000/{n}\n")),
                with(format!("doi: 10.2000/{n}\n")),
            );
            assert_eq!(count, (1, 1, 1), "round {round}, {n}: {:?}", visible.keys());
        }
        // The report of an import tells the old names as links, on purpose: it is not in this folder.
        let mut lost = d.index.read(|index| index.unresolved());
        lost.retain(|link| link.from.as_str().starts_with("References/"));
        assert!(lost.is_empty(), "round {round}: {lost:?}");
    }
}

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
        "merge" => merge_all(&shelf),
        "import" => {
            let choices = ImportChoices {
                export_path: "library.json".into(),
                rename_to_current_keys: true,
                ..Default::default()
            };
            let plan = library::file_import::plan(&shelf.library, &choices).unwrap().plan;
            // What the other one did first is left, or said.
            println!("{:?}", block_on(shelf.import(&plan, &choices, &mut |_, _| (), &|| false)));
        }
        "edit" => {
            println!("\nready");
            loop {
                let was = vault.read(&path("a.md")).unwrap();
                let first = was.lines().next().unwrap();
                vault.replace(&path("a.md"), was.as_bytes(), format!("{first}\nours\n").as_bytes()).ok();
            }
        }
        other => panic!("{other}"),
    }
}
