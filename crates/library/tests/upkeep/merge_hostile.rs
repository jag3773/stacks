//! Merges where the plugin's own way would break a note, or point a link to the wrong file.

use super::{
    merge::{go, plan},
    *,
};

const A: &str = "References/a.md";
const B: &str = "References/b.md";

/// The kept note once the other is merged into it.
fn merged(keep: &str, drop: &str) -> String {
    let s = with(&[(A, keep), (B, drop)]);
    let r = go(&s, &[plan(&s, A, B)]);
    assert_eq!(r.stopped, None);
    s.text(A)
}

#[test]
fn a_property_that_holds_others_is_carried_as_it_is_written() {
    let sync = "kindle-sync:\n  bookId: '123'\n  title: A title # as sold\n";
    let kept = merged("---\ncitekey: a\n---\nx\n", &format!("---\ncitekey: b\n{sync}---\nx\n"));
    assert_eq!(kept, format!("---\ncitekey: a\n{sync}---\nx\n"));
    // At the place of an empty one there is none: it goes at the end.
    let kept = merged("---\nkindle-sync:\ncitekey: a\n---\n", &format!("---\n{sync}---\n"));
    assert_eq!(kept, format!("---\ncitekey: a\n{sync}---\n"));
}

#[test]
fn properties_that_end_the_file_are_closed_before_the_text_comes() {
    assert_eq!(merged("---\ncitekey: a\n---", "New.\n"), "---\ncitekey: a\n---\n## Merged from b\n\nNew.\n");
}

#[test]
fn the_pdf_of_the_kept_note_stays_its_pdf() {
    let kept = merged(
        "---\nattachments: [\"[[mine.pdf]]\"]\n---\n",
        "---\npdf: \"[[theirs.pdf]]\"\nattachments: [\"[[more.pdf]]\"]\n---\n",
    );
    assert_eq!(kept, "---\nattachments: [\"[[mine.pdf]]\", \"[[theirs.pdf]]\", \"[[more.pdf]]\"]\n---\n");
}

#[test]
fn a_name_with_an_apostrophe_does_not_break_properties_in_single_quotes() {
    let keep = "References/O'Brien.md";
    let s = with(&[(keep, ""), (B, ""), ("n.md", "---\nx: '[[b]]' # why\ny:\n  - '[[b|B]]'\n---\n[[b]]\n")]);
    let r = go(&s, &[plan(&s, keep, B)]);
    assert_eq!((r.stopped, r.links_changed), (None, 3));
    assert_eq!(s.prop("n.md", "x").as_deref(), Some("[[O'Brien]]"));
    assert_eq!(s.list("n.md", "y"), ["[[O'Brien|B]]"]);
    assert!(s.text("n.md").ends_with("---\n[[O'Brien]]\n") && s.text("n.md").contains("# why"), "{}", s.text("n.md"));
}

#[test]
fn a_link_that_would_lead_elsewhere_from_the_kept_note_is_written_in_full() {
    let s = with(&[
        ("References/a.md", "Mine: ![[fig.png]]\n"),
        ("References/fig.png", "1"),
        ("References/sub/b.md", "---\ncover: \"[[fig.png]]\"\n---\nTheirs: ![[fig.png|300]] and [t](fig.png)\n"),
        ("References/sub/fig.png", "2"),
    ]);
    let r = go(&s, &[plan(&s, A, "References/sub/b.md")]);
    assert_eq!(r.stopped, None);
    assert_eq!(
        s.text(A),
        "---\ncover: \"[[References/sub/fig.png]]\"\n---\nMine: ![[fig.png]]\n\n## Merged from b\n\nTheirs: ![[References/sub/fig.png|300]] and [t](References/sub/fig.png)\n"
    );
}

#[test]
fn notes_of_the_same_name_in_two_folders_are_told_apart() {
    let (keep, drop) = ("References/one/s.md", "References/two/s.md");
    let s = with(&[
        (keep, "K\n"),
        (drop, "D\n"),
        ("References/two/near.md", "[[s]]\n"),
        ("n.md", "[[References/two/s]] [[References/one/s]]\n"),
    ]);
    let r = go(&s, &[plan(&s, keep, drop)]);
    assert_eq!((r.stopped, r.links_changed), (None, 2));
    assert_eq!(s.text("References/two/near.md"), "[[References/one/s]]\n");
    assert_eq!(s.text("n.md"), "[[References/one/s]] [[References/one/s]]\n");
}

#[test]
fn a_file_that_is_not_utf8_stops_the_merge_only_when_it_links_to_the_note() {
    let s = with(&[(A, ""), (B, "")]);
    s.vault.disk.put("latin1.md", b"caf\xe9 [[a]]");
    assert_eq!(go(&s, &[plan(&s, A, B)]).merged, 1);
    let s = with(&[(A, ""), (B, "Mine.\n")]);
    s.vault.disk.put("latin1.md", b"caf\xe9 [[b]]");
    let why = library::merge::plan_merge(&s.library, &path(A), &path(B)).unwrap_err().to_string();
    assert!(why.contains("latin1.md"), "{why}");
}

#[test]
fn what_another_program_saves_during_the_merge_is_kept() {
    // Into the kept note, and into a note whose link is being changed.
    let s = with(&[(A, "Mine.\n"), (B, "Theirs.\n"), ("n.md", "[[b]]\n")]);
    let plan_of = plan(&s, A, B);
    let seen = std::sync::Mutex::new(Vec::new());
    s.vault.after_read(move |disk, p| {
        let mut seen = seen.lock().unwrap();
        if [A, "n.md"].contains(&p.as_str()) && !seen.contains(p) {
            seen.push(p.clone());
            disk.put(p.as_str(), disk.text(p.as_str()).unwrap() + "Later.\n");
        }
    });
    let r = go(&s, &[plan_of]);
    assert_eq!(r.stopped, None);
    assert_eq!(s.text(A), "Mine.\nLater.\n\n## Merged from b\n\nTheirs.\n");
    assert_eq!(s.text("n.md"), "[[a]]\nLater.\n");
}

#[test]
fn an_edit_of_the_other_note_at_the_last_moment_keeps_it_out_of_the_trash() {
    let s = with(&[(A, "Mine.\n"), (B, "Theirs.\n"), ("n.md", "[[b]]\n")]);
    let plan_of = plan(&s, A, B);
    // Saved while the links of another note are being changed, after the text was copied.
    s.vault.after_read(|disk, p| {
        if p.as_str() == "n.md" {
            disk.put(B, "Theirs.\n\nLast thought.\n");
        }
    });
    let r = go(&s, &[plan_of]);
    assert_eq!((r.merged, r.stopped.is_some()), (0, true));
    assert_eq!(s.text(B), "Theirs.\n\nLast thought.\n");
    assert!(s.vault.disk.trashed().is_empty());
}

#[test]
fn a_link_inside_another_and_one_written_during_the_merge_follow_too() {
    let s = with(&[
        (A, "Mine.\n"),
        (B, "Theirs.\n"),
        ("n.md", "[![cover](References/b.md)](References/b.md)\n"),
        ("z.md", ""),
    ]);
    let plan_of = plan(&s, A, B);
    s.vault.after_read(|disk, p| {
        if p.as_str() == "n.md" && disk.text("z.md").as_deref() == Some("") {
            disk.put("z.md", "[[b]]\n");
        }
    });
    let r = go(&s, &[plan_of]);
    assert_eq!((r.stopped, r.links_changed, r.files_changed), (None, 3, 2));
    assert_eq!(s.text("n.md"), "[![cover](a.md)](a.md)\n");
    assert_eq!(s.text("z.md"), "[[a]]\n");
}
