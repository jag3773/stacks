//! Notes as they come from other programs and other systems: line ends of Windows, a byte-order mark, names
//! that no link can hold, code that is not closed, and two operations at once.

use std::sync::{Arc, Barrier, Mutex};

use library::{
    batch::BatchAction,
    batch_actions::BatchActions,
    maintenance::{apply_repair, check},
    merge::{MergeOutcome, plan_merge},
    traits::LibraryError,
};

use super::{
    merge::{go, plan},
    *,
};

const A: &str = "References/a.md";
const B: &str = "References/b.md";

fn merged(files: &[(&str, &str)]) -> (Setup, MergeOutcome) {
    let s = with(files);
    let r = go(&s, &[plan(&s, A, B)]);
    (s, r)
}

#[test]
fn a_byte_order_mark_is_not_text_of_the_note() {
    let (s, r) = merged(&[(A, "# T\n\nShared.\n"), (B, "\u{feff}# T\n\nShared.\n\nNew.\n")]);
    assert_eq!(r.stopped, None);
    assert_eq!(s.text(A), "# T\n\nShared.\n\n## Merged from b\n\nNew.\n");
    let (s, r) = merged(&[(A, "Shared.\n"), (B, "\u{feff}Shared.\n")]);
    assert_eq!((r.stopped, s.text(A).as_str()), (None, "Shared.\n"));
    let (s, r) = merged(&[(A, "\u{feff}Mine.\n"), (B, "---\nsync:\n  id: 1\n---\n")]);
    assert_eq!((r.stopped, s.text(A).as_str()), (None, "\u{feff}---\nsync:\n  id: 1\n---\nMine.\n"));
}

#[test]
fn every_value_of_the_older_pdf_property_is_kept() {
    let two = "---\ncitekey: b\npdf: [\"[[one.pdf]]\", \"[[two.pdf]]\"]\n---\n";
    let (s, r) = merged(&[(A, "---\ncitekey: a\n---\n"), (B, two)]);
    assert_eq!(r.stopped, None);
    assert_eq!(s.list(A, "attachments"), ["[[one.pdf]]", "[[two.pdf]]"]);

    let s = with(&[(B, two), ("one.pdf", ""), ("two.pdf", "")]);
    let repairs = check(&s.library).unwrap().repairs;
    assert!(run(async { apply_repair(&s.library.exclusive().await.unwrap(), &repairs[0]) }).unwrap());
    assert_eq!(s.list(B, "attachments"), ["[[one.pdf]]", "[[two.pdf]]"]);
}

#[test]
fn a_kept_note_whose_name_no_link_can_hold_is_refused_before_anything_is_written() {
    for keep in ["References/C# notes.md", "References/a^1.md", "References/a|b.md", "References/x]].md"] {
        let s = with(&[(keep, "Mine.\n"), (B, "Theirs.\n"), ("n.md", "[[b]] and [b](References/b.md)\n")]);
        let before = s.everything();
        let r = plan_merge(&s.library, &path(keep), &path(B)).map(|plan| go(&s, &[plan]));
        let lost = s.vault.disk.text(B).is_none() && !s.library_reaches("n.md", keep);
        assert!(!lost, "{keep}: {}", s.text("n.md"));
        if r.is_err() || r.is_ok_and(|r| r.merged == 0) {
            assert_eq!(s.everything(), before, "{keep}");
        }
    }
}

#[test]
fn a_link_that_cannot_be_changed_stops_the_merge_before_anything_is_written() {
    let keep = "References/O'Brien.md";
    let s = with(&[(keep, "Mine.\n"), (B, "Theirs.\n"), ("m.md", "[[b]]\n"), ("n.md", "---\nx:\n  y: '[[b]]'\n---\n")]);
    let before = s.everything();
    let why = plan_merge(&s.library, &path(keep), &path(B)).unwrap_err().to_string();
    assert!(why.contains("n.md"), "{why}");
    // Written since the preview.
    s.vault.disk.put("n.md", "");
    let plan = plan(&s, keep, B);
    s.vault.disk.put("n.md", "---\nx:\n  y: '[[b]]'\n---\n");
    let r = go(&s, &[plan]);
    assert!(r.stopped.is_some_and(|why| why.to_string().contains("n.md")));
    assert_eq!(s.everything(), before);
}

#[test]
fn links_after_code_that_only_looks_open_are_found() {
    for text in [
        "Press ` first.\r\n\r\n[[b]]\r\n\r\nThen ` again.\r\n",
        "````md\n```\n````\n\n[[b]]\n",
        "Press ` first.\n\nThen `one` [[b]] `two`.\n",
        "```one``` line\n\n[[b]]\n",
        "```\n```js\n```\n\n[[b]]\n",
    ] {
        let (s, r) = merged(&[(A, ""), (B, ""), ("n.md", text)]);
        assert_eq!((r.stopped, r.links_changed), (None, 1), "{text}");
        assert_eq!(s.text("n.md"), text.replace("[[b]]", "[[a]]"));
    }
}

#[test]
fn a_reference_that_is_not_utf8_does_not_end_a_scope() {
    let s = with(&[(A, "[[b]]\n"), (B, "")]);
    s.vault.disk.put("References/old.md", b"caf\xe9 [[b]]");
    let http = FakeHttp::new(|_| Reply::offline());
    let scope = BatchActions::new(&s.library, &http).linking_to(&path(B)).unwrap();
    assert_eq!(scope.files, [path(A), path("References/old.md")]);
}

#[test]
fn windows_line_ends_stay_and_a_merge_done_again_adds_nothing() {
    let files = [
        (A, "---\r\ncitekey: a\r\n---\r\n# T\r\n\r\nShared.\r\n"),
        (
            B,
            "---\r\ncitekey: b\r\npublisher: P\r\nsync:\r\n  id: 1\r\n---\r\n# T\r\n\r\nShared.\r\n\r\nNew,\r\nlines.\r\n",
        ),
    ];
    let s = with(&files);
    s.vault.disk.fail_once(Op::Trash, "", LibraryError::Io("disk".into()));
    assert!(go(&s, &[plan(&s, A, B)]).stopped.is_some());
    let first = s.text(A);
    assert!(
        first.starts_with("---\r\ncitekey: a\r\npublisher: P\r\nsync:\r\n  id: 1\r\n---\r\n# T\r\n\r\nShared.\r\n"),
        "{first:?}"
    );
    assert_eq!(go(&s, &[plan(&s, A, B)]).stopped, None);
    assert_eq!(s.text(A), first);
    assert_eq!(first.matches('\n').count(), first.matches("\r\n").count(), "{first:?}");
}

#[test]
fn names_that_differ_by_case_or_accent_encoding_are_one_note() {
    let (keep, drop) = ("References/a.md", "References/Zoe\u{308}.md");
    let s = with(&[(keep, ""), (drop, "x\n"), ("n.md", "[[zo\u{eb}]] ![[ZOË#h|z]] [z](References/Zo%C3%AB.md)\n")]);
    let plan = plan_merge(&s.library, &path(keep), &path("references/zo\u{eb}.md")).unwrap();
    let r = go(&s, &[plan]);
    assert_eq!((r.stopped, r.links_changed), (None, 3));
    assert_eq!(s.text("n.md"), "[[a]] ![[a#h|z]] [z](a.md)\n");
    assert!(s.vault.disk.text(drop).is_none());
}

/// Two edits that read the note at the same moment: the later write must not undo the earlier one.
#[test]
fn two_operations_on_one_note_at_once_both_stay() {
    for _ in 0..200 {
        let s = with(&[(A, "Start.\n")]);
        let at_once = Arc::new(Barrier::new(2));
        std::thread::scope(|threads| {
            for line in ["One.\n", "Two.\n"] {
                let (library, at_once) = (s.library.clone(), at_once.clone());
                threads.spawn(move || {
                    at_once.wait();
                    library.edit_text(&path(A), |text| Ok(format!("{text}{line}"))).unwrap();
                });
            }
        });
        let text = s.text(A);
        assert!(text.contains("One.") && text.contains("Two."), "{text}");
    }
}

#[test]
fn a_library_stopped_during_a_lookup_writes_nothing() {
    let text = "---\ndoi: 10.1000/x\n---\nMine.\n";
    let s = with(&[("References/n.md", text)]);
    let other = s.library.clone();
    let http = FakeHttp::new(move |_| {
        other.cancel();
        Reply::json(r#"{"message":{"type":"book","title":["Found"]}}"#)
    });
    let r = run(BatchActions::new(&s.library, &http).apply(&path("References/n.md"), &BatchAction::Complete));
    assert_eq!((r, s.text("References/n.md").as_str()), (Err(LibraryError::Cancelled), text));
}

#[test]
fn a_merge_stopped_between_two_links_is_finished_by_the_next_one() {
    let s = with(&[(A, ""), (B, "Theirs.\n"), ("m.md", "[[b]]\n"), ("n.md", "[[b]]\n")]);
    let plan_of = plan(&s, A, B);
    let library = s.library.clone();
    s.vault.after_read(move |disk, p| {
        if p.as_str() == "n.md" && disk.text("m.md").unwrap().contains("[[a]]") {
            library.cancel();
        }
    });
    assert_eq!(go(&s, &[plan_of]).stopped, Some(LibraryError::Cancelled));
    assert_eq!((s.text("m.md").as_str(), s.text("n.md").as_str()), ("[[a]]\n", "[[b]]\n"));
    assert!(s.vault.disk.trashed().is_empty());
    let s = Setup { library: library_over(s.vault.clone(), Settings::default()), vault: s.vault };
    s.vault.after_read(|_, _| {});
    assert_eq!(go(&s, &[plan(&s, A, B)]).stopped, None);
    assert_eq!((s.text(A).matches("Theirs.").count(), s.text("n.md").as_str()), (1, "[[a]]\n"));
}

#[test]
fn a_repair_keeps_what_is_saved_meanwhile_and_loses_nothing_when_the_disk_refuses() {
    let text = "---\ncitekey: b # mine\npdf: \"[[b.pdf]]\"\n---\nText.  \n";
    let s = with(&[(B, text), ("b.pdf", "")]);
    let repair = check(&s.library).unwrap().repairs.remove(0);
    let go = || run(async { apply_repair(&s.library.exclusive().await.unwrap(), &repair) });
    for op in [Op::Read, Op::Write] {
        s.vault.disk.fail_once(op, B, LibraryError::Io("disk".into()));
        assert_eq!(go(), Err(LibraryError::Io("disk".into())));
        assert_eq!(s.text(B), text);
    }
    let once = Mutex::new(true);
    s.vault.after_read(move |disk, p| {
        if p.as_str() == B && std::mem::take(&mut *once.lock().unwrap()) {
            disk.put(B, text.replace("Text.", "Later."));
        }
    });
    assert_eq!(go(), Ok(true));
    assert_eq!(s.text(B), "---\ncitekey: b # mine\nattachments:\n  - \"[[b.pdf]]\"\n---\nLater.  \n");
}

#[test]
fn a_very_large_note_merges_in_a_moment() {
    let mut keep: String = (0..20_000).map(|i| format!("Paragraph {i} with `code` and [a](x{i}\n\n")).collect();
    // Links that never close, on one line.
    keep.push_str(&"[".repeat(200_000));
    keep.push_str(&"[a](".repeat(40_000));
    let drop: String = (0..20_000).map(|i| format!("Other {i} (with [text]( \n\n")).collect();
    let began = std::time::Instant::now();
    let (s, r) = merged(&[(A, &keep), (B, &drop)]);
    assert_eq!(r.stopped, None);
    assert!(s.text(A).contains("Other 19999"));
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

/// Notes put together at random from what breaks a careless merge.
#[test]
fn whatever_the_notes_hold_nothing_is_lost_and_a_second_merge_adds_nothing() {
    const PIECES: [&str; 14] = [
        "Word# and [[b]].",
        "`[[b]]` in code #",
        "Press ` once #",
        "```\n[[b]] #\n\n# not a title\n```",
        "````\n```\n#\n````",
        "```x``` #",
        "## Part #",
        "> [!quote] #\n> [b](b.md)",
        "- item #\n  ```\n  [[b]]\n  ```",
        "| [[b\\|B]] | # |",
        "<!-- stacks:annotations:start -->\nMark #\n<!-- stacks:annotations:end -->",
        "Shared.",
        "~~~\n[[b]] #\n~~~",
        "[![#](b.md)](b.md)",
    ];
    const HEADS: [&str; 6] = [
        "",
        "---\ntags: [x, y#]\n---\n",
        "---\n---\n",
        "---\nrelated: \"[[b]]\"\ntitle: T # c\n---\n",
        "---\nsync:\n  id: 1 # why\nabstract: |\n  one\n\n  two #\n---\n",
        "---\npdf: [\"[[one.pdf]]\"]\nn: 1.10\n---\n",
    ];
    let mut seed = 7u32;
    let mut pick = move |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % n
    };
    for round in 0..300 {
        let mut note = |name: &str| {
            let mut body: Vec<String> = Vec::new();
            for i in 0..pick(6) {
                body.push(PIECES[pick(PIECES.len())].replace('#', &format!("#{name}{i}").replace("##", "#")));
            }
            let text = HEADS[pick(HEADS.len())].replace("y#", "y") + &body.join("\n\n") + ["", "\n", "\n\n"][pick(3)];
            let text = if pick(3) == 0 { text.replace('\n', "\r\n") } else { text };
            if pick(5) == 0 { format!("\u{feff}{text}") } else { text }
        };
        let (keep, drop, other) = (note("k"), note("d"), note("o"));
        let s = with(&[(A, &keep), (B, &drop), ("n.md", &other)]);
        let told = || format!("round {round}\n{keep:?}\n{drop:?}\n{other:?}\n{:?}", s.vault.disk.text(A));
        s.vault.disk.fail_once(Op::Trash, "", LibraryError::Io("disk".into()));
        let first = go(&s, &[plan(&s, A, B)]).stopped.unwrap();
        assert!(matches!(first, LibraryError::Io(_)), "{first} {}", told());
        let once = s.text(A);
        assert_eq!(go(&s, &[plan(&s, A, B)]).stopped, None, "{}", told());
        assert_eq!(s.text(A), once, "{}", told());
        let has = |text: &str, i: usize, name: &str| text.contains(&format!("#{name}{i}"));
        for i in 0..6 {
            let heading = drop.contains(&format!("## Part #d{i}"));
            assert!(heading || !has(&drop, i, "d") || has(&once, i, "d"), "{}", told());
            assert!(!has(&keep, i, "k") || has(&once, i, "k"), "{}", told());
        }
        for text in [once, s.text("n.md")] {
            let real = ["and [[b]]", "[[b\\|B]]", "> [b](b.md)", "](b.md)](b.md)", "related: \"[[b]]\""];
            assert!(!real.iter().any(|link| text.contains(link)), "{text:?} {}", told());
            assert_eq!(text.matches("`[[a]]`").count(), 0, "{}", told());
        }
    }
}

impl Setup {
    /// Every link of a note leads to this file.
    fn library_reaches(&self, note: &str, file: &str) -> bool {
        let text = self.text(note);
        let links = library::links::find_links(&text);
        let to = |l: &library::links::FoundLink| self.library.links().resolve(&l.target, &path(note));
        links.len() == 2 && links.iter().all(|l| to(l) == Some(path(file)))
    }
}
