//! The program is killed (SIGKILL, at a random moment) in the middle of its work on a real vault, and started
//! again. Nothing is lost, and the work ends as if it had not been stopped.

use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime},
};

use library::settings::SETTINGS_PATH;
use platform::atomic::staged_by;

use super::{journeys::paper, *};

/// The work of the child, its vault, its cache and its tablet folder: the child is this very test, run again.
pub const JOB: &str = "STACKS_HOST_JOB";

/// Kills of each work. A longer run: `STACKS_KILLS=500`.
fn kills() -> usize {
    std::env::var("STACKS_KILLS").ok().and_then(|n| n.parse().ok()).unwrap_or(12)
}

struct Place {
    root: TempDir,
    cache: TempDir,
    tablet: TempDir,
}

impl Place {
    fn new(files: &[(String, Vec<u8>)]) -> Place {
        let place = Place {
            root: TempDir::new("killed"),
            cache: TempDir::new("killed-cache"),
            tablet: TempDir::new("killed-tablet"),
        };
        files.iter().for_each(|(name, bytes)| put(&place.root, name, bytes));
        place
    }

    fn start(&self, job: &str) -> (Child, BufReader<std::process::ChildStdout>) {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "to_kill::the_child", "--nocapture"])
            .env(JOB, format!("{job}|{}|{}|{}", self.root.display(), self.cache.display(), self.tablet.display()))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while line != "ready\n" {
            line.clear();
            assert!(out.read_line(&mut line).unwrap() > 0, "{job}: the child did not start");
        }
        (child, out)
    }

    /// Runs a work to its end, and says how long it took.
    fn run(&self, job: &str) -> Duration {
        let (mut child, out) = self.start(job);
        let start = Instant::now();
        out.lines().for_each(drop);
        let took = start.elapsed();
        assert!(child.wait().unwrap().success(), "{job} failed, in {:?}", self.names());
        took
    }

    /// Kills a work after a while. It says how many files the kill left half written, which it makes a day old:
    /// younger ones could be those of another computer, and stay.
    fn kill(&self, job: &str, after: Duration) -> usize {
        self.kill_when(job, |_| std::thread::sleep(after))
    }

    /// `kill`, as soon as `wait` returns.
    fn kill_when(&self, job: &str, wait: impl FnOnce(&mut Child)) -> usize {
        let (mut child, _out) = self.start(job);
        wait(&mut child);
        child.kill().unwrap();
        child.wait().unwrap();
        let yesterday = SystemTime::now() - Duration::from_secs(86_400);
        let mut staged = 0;
        for folder in [&*self.root, &*self.tablet] {
            for left in all_files(folder).into_keys().filter(|name| staged_by(last(name)).is_some()) {
                let file = fs::File::options().write(true).open(folder.join(left)).unwrap();
                file.set_modified(yesterday).unwrap();
                staged += 1;
            }
        }
        staged
    }

    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        all_files(&self.root)
    }

    fn names(&self) -> Vec<String> {
        self.files().into_keys().collect()
    }

    /// The notes and the files of the user, without the reports of the imports.
    fn visible(&self) -> BTreeMap<String, Vec<u8>> {
        let mut files = without_held(self.files());
        files.retain(|name, _| !name.starts_with('.') && !name.contains(" import "));
        files
    }
}

fn last(name: &str) -> &str {
    name.rsplit('/').next().unwrap()
}

/// Without the hidden files a kill left just as they changed places with another. Their name says their date, so they
/// cannot be made old here; a launch a minute later deals with them, and `editor` has a test of that.
fn without_held(mut files: BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    files.retain(|name, _| !last(name).starts_with(".stacks-") || staged_by(last(name)).is_some());
    files
}

/// Kills `job` at random moments of its course; `after` then starts the program again and looks.
fn killed(files: &[(String, Vec<u8>)], job: &str, after: impl Fn(&Place, usize)) {
    let whole = Place::new(files);
    if job == "trip" {
        send_and_read(&whole);
    }
    let took = whole.run(job);
    let mut seed = 0x5eed_u64;
    for n in 0..kills() {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let place = Place::new(files);
        if job == "trip" {
            send_and_read(&place);
        }
        place.kill(job, took.mul_f64((seed >> 40) as f64 / (1_u64 << 24) as f64));
        after(&place, n);
    }
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    files.iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec())).collect()
}

#[test]
fn a_killed_import_is_undone_or_finished() {
    let mut files = Vec::new();
    let mut records = Vec::new();
    for n in 0..12 {
        let note = format!("---\ndoi: 10.1000/{n}   # mine\n---\nMine {n}, see [[old {}]].\r\n", (n + 1) % 12);
        files.push((format!("References/old {n}.md"), note.into_bytes()));
        files.push((
            format!("Drafts/d{n}.md"),
            format!("As [[old {n}|he]] says, [so](<../References/old {n}.md>).\n").into(),
        ));
        records.push(format!(r#"{{"id": "key{n}", "type": "book", "title": "Title {n}", "DOI": "10.1000/{n}"}}"#));
        records.push(format!(r#"{{"id": "new{n}", "type": "book", "title": "New {n}", "DOI": "10.2000/{n}"}}"#));
    }
    files.push(("library.json".into(), format!("[{}]", records.join(",")).into_bytes()));
    let whole = Place::new(&files);
    let before = whole.visible();
    whole.run("import");
    let done = whole.visible();
    assert!(done.contains_key("References/key3.md") && done.contains_key("References/new3.md"), "{:?}", done.keys());
    killed(&files, "import", |place, n| {
        let (work, wanted) = if n % 2 == 0 { ("undo", &before) } else { ("import", &done) };
        place.run(work);
        same(&place.visible(), wanted, n);
    });
}

#[test]
fn a_killed_undo_is_finished_by_another() {
    let mut files = Vec::new();
    for n in 0..12 {
        files.push((
            format!("References/old {n}.md"),
            format!("---\ndoi: 10.1000/{n}\n---\n[[old {}]]\n", (n + 1) % 12).into(),
        ));
    }
    let records: Vec<String> = (0..12)
        .map(|n| format!(r#"{{"id": "key{n}", "type": "book", "title": "T {n}", "DOI": "10.1000/{n}"}}"#))
        .collect();
    files.push(("library.json".into(), format!("[{}]", records.join(",")).into_bytes()));
    let before = Place::new(&files).visible();
    let took = {
        let place = Place::new(&files);
        place.run("import");
        place.run("undo")
    };
    for n in 0..kills() {
        let place = Place::new(&files);
        place.run("import");
        place.kill("undo", took.mul_f64(n as f64 / kills() as f64));
        place.run("undo");
        same(&place.visible(), &before, n);
    }
}

#[test]
fn a_killed_merge_is_finished_by_another() {
    let mut files = owned(&[
        ("References/a.md", "---\ncitekey: a\ndoi: 10.1000/x\n---\n# T\n\nKept.\n"),
        ("References/b.md", "---\ncitekey: b\ndoi: 10.1000/x\npublisher: P\n---\n# T\n\nOnly here, see [[d1]].\n"),
    ]);
    for n in 0..25 {
        files.push((format!("Drafts/d{n}.md"), format!("[[b]] and [[b#T|t]] {n}\r\n").into_bytes()));
    }
    let whole = Place::new(&files);
    whole.run("merge");
    let done = whole.visible();
    killed(&files, "merge", |place, n| {
        place.run("merge");
        same(&place.visible(), &done, n);
        // One note, and the file that says where it was.
        let trash: Vec<String> = place.names().into_iter().filter(|name| name.starts_with(".trash/")).collect();
        assert_eq!(trash.iter().filter(|name| *name != ".trash/.origins").count(), 1, "kill {n}: {trash:?}");
    });
}

#[test]
fn a_killed_filing_of_the_inbox_is_finished_by_another() {
    if !made::pdfium() {
        return;
    }
    let mut files =
        owned(&[("Inbox/clip.md", "---\ntitle: A page\nsource: https://example.org/page\n---\nClipped.\n")]);
    files.push(("Inbox/quiet.pdf".into(), paper(false)));
    for n in 0..4 {
        let title = format!("Report number {n}");
        let page = made::PageOf { text: vec![made::text(72., 700., &title)], annots: vec![] };
        let info: &[_] = &[("Title", title.as_str()), ("Author", "A. Writer")];
        let bytes = made::build_pdf(&[page], &made::Options { info, ..Default::default() });
        files.push((format!("Inbox/scan {n}.pdf"), bytes));
    }
    let whole = Place::new(&files);
    whole.run("inbox");
    let done = whole.visible();
    assert!(!done.keys().any(|name| name.starts_with("Inbox/")), "{:?}", done.keys());
    killed(&files, "inbox", |place, n| {
        place.run("inbox");
        same(&place.visible(), &done, n);
    });
}

/// The PDF goes to the tablet, whose reader saves its highlights.
fn send_and_read(place: &Place) {
    let settings = format!(r#"{{"tabletFolder": {:?}, "returnStatus": "reviewing"}}"#, place.tablet.to_str().unwrap());
    put(&place.root, SETTINGS_PATH, settings);
    place.run("send");
    assert_eq!(fs::read(place.tablet.join("a b.pdf")).unwrap(), paper(false));
    fs::write(place.tablet.join("a b.pdf"), paper(true)).unwrap();
}

#[test]
fn a_killed_return_from_the_tablet_is_finished_by_another() {
    if !made::pdfium() {
        return;
    }
    let mut files = owned(&[("References/a.md", "---\nattachments: [\"[[a b.pdf]]\"]\nstatus: reading\n---\nMine.\n")]);
    files.push(("References/attachments/a b.pdf".into(), paper(false)));
    let whole = Place::new(&files);
    send_and_read(&whole);
    whole.run("trip");
    let done = whole.visible();
    assert_eq!(done["References/attachments/a b.pdf"], paper(true));
    assert!(String::from_utf8_lossy(&done["References/a.md"]).contains("quick brown"));
    killed(&files, "trip", |place, n| {
        place.run("trip");
        same(&place.visible(), &done, n);
        assert_eq!(fs::read(place.tablet.join("a b.pdf")).unwrap(), paper(true), "kill {n}");
    });
}

/// Killed while it sends: the folder of the tablet, which other programs sync, keeps nothing half made.
#[test]
fn a_killed_send_leaves_nothing_in_the_tablet_folder() {
    let mut files = owned(&[("References/a.md", "---\nattachments: [\"[[a b.pdf]]\"]\n---\n")]);
    files.push(("References/attachments/a b.pdf".into(), [b"%PDF-1.7\n".to_vec(), vec![b'x'; 30_000_000]].concat()));
    let settings = |place: &Place| {
        put(&place.root, SETTINGS_PATH, format!(r#"{{"tabletFolder": {:?}}}"#, place.tablet.to_str().unwrap()));
    };
    let whole = Place::new(&files);
    settings(&whole);
    let took = whole.run("send");
    let (mut staged, mut n) = (0, 0);
    // The work may be quicker than when it was measured: it goes on until a kill came in the middle of the write.
    while n < kills() || staged == 0 {
        assert!(n < 40 * kills(), "no kill came in the middle of the write");
        let place = Place::new(&files);
        settings(&place);
        // A fast disk writes the file between two moments chosen in advance: every other kill waits to see it.
        staged += if n % 2 == 0 {
            place.kill("send", took.mul_f64((n % kills()) as f64 / kills() as f64))
        } else {
            place.kill_when("send", |child| {
                while !all_names(&place.tablet).any(|name| name.ends_with(".tmp"))
                    && child.try_wait().unwrap().is_none()
                {
                    std::thread::yield_now();
                }
            })
        };
        place.run("send");
        let sent = without_held(all_files(&place.tablet));
        assert_eq!(sent.keys().collect::<Vec<_>>(), ["a b.pdf"], "kill {n}");
        assert!(sent["a b.pdf"] == files[1].1, "kill {n}");
        n += 1;
    }
}

fn all_names(folder: &Path) -> impl Iterator<Item = String> {
    fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
}

#[track_caller]
fn same(now: &BTreeMap<String, Vec<u8>>, wanted: &BTreeMap<String, Vec<u8>>, n: usize) {
    let text = |bytes: &[u8]| String::from_utf8_lossy(&bytes[..bytes.len().min(600)]).into_owned();
    assert_eq!(now.keys().collect::<Vec<_>>(), wanted.keys().collect::<Vec<_>>(), "kill {n}");
    for (name, bytes) in now {
        assert!(*bytes == wanted[name], "kill {n}, {name}:\n{}\ninstead of:\n{}", text(bytes), text(&wanted[name]));
    }
}
