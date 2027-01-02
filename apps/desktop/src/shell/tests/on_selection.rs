use super::properties::{Window, open};
use super::*;

impl Window<'_> {
    pub(super) fn pick(&mut self, text: &str, picked: &str) {
        let at = text.find(picked).unwrap();
        self.shell.update(self.cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load(text.into(), at, cx)));
        self.settle();
        for _ in picked.chars() {
            self.cx.simulate_keystrokes("shift-right");
        }
        assert_eq!(self.shell.read_with(self.cx, |s, cx| s.pane().editor.read(cx).selected().to_string()), picked);
    }

    pub(super) fn selected(&mut self) -> String {
        self.shell.read_with(self.cx, |s, cx| s.pane().editor.read(cx).selected().to_string())
    }

    pub(super) fn told(&mut self, part: &str) -> bool {
        self.shell.read_with(self.cx, |s, _| s.told(Tone::Info, part))
    }
}

#[gpui::test]
fn a_comment_leaves_the_marker_of_its_line(cx: &mut TestAppContext) {
    let mut w = open(cx, "comment-marker", "");
    for (text, picked, with) in [
        ("# Title\n\nend", "# Title", "# {==Title==}{>>ok<<}\n\nend"),
        ("- a word\n- two", "- a word", "- {==a word==}{>>ok<<}\n- two"),
        ("- [ ] bake", "- [ ] bake", "- [ ] {==bake==}{>>ok<<}"),
        ("> café\n> more", "> café\n> more", "> {==café==}{>>ok<<}\n> more"),
        ("> [!NOTE]\n> The text", "> [!NOTE]\n> The text", "> [!NOTE]\n> {==The text==}{>>ok<<}"),
        ("> [!NOTE] Its title", "title", "> [!NOTE] Its {==title==}{>>ok<<}"),
        ("> [!TIP]- Title\n> body", "> [!TIP]- Title", "> [!TIP]- {==Title==}{>>ok<<}\n> body"),
        ("one\ntwo\nthree", "one\ntwo", "{==one==}{>>ok<<}\ntwo\nthree"),
        ("a {==b==}{>>c<<}\nd", "a {==b==}{>>c<<}\nd", "a {==b==}{>>c<<}\n{==d==}{>>ok<<}"),
        ("{==b==}{>>c<<}word", "word", "{==b==}{>>c<<}{==word==}{>>ok<<}"),
    ] {
        w.pick(text, picked);
        w.keys("secondary-shift-m");
        w.typed("ok");
        assert_eq!(w.text(), with, "{text:?}");
    }
}

#[gpui::test]
fn a_comment_that_cannot_be_is_told(cx: &mut TestAppContext) {
    let mut w = open(cx, "comment-refused", "");
    for (text, picked, why) in [
        ("```\ncode\n```\nend", "code", "code block"),
        ("```\ncode\n```\nend", "```\ncode\n```", "code block"),
        ("a\n\nb", "\n", "Nothing to comment"),
        ("a {==word==}{>>said<<} here", "a {==word==}{>>said<<} here", "already has a comment"),
    ] {
        w.pick(text, picked);
        w.shell.update(w.cx, |s, _| s.toasts.clear());
        w.keys("secondary-shift-m");
        assert_eq!(w.text(), text);
        assert!(w.told(why), "{text:?}: {why}");
    }
}

#[gpui::test]
fn a_link_leaves_the_marker_of_its_line(cx: &mut TestAppContext) {
    let mut w = open(cx, "link-marker", "");
    for (text, picked, with) in [
        ("# Title\n\nend", "# Title", "# [Title]()\n\nend"),
        ("- [ ] find a café", "- [ ] find a café", "- [ ] [find a café]()"),
    ] {
        w.pick(text, picked);
        w.keys("secondary-k");
        assert_eq!(w.text(), with);
    }
    w.cx.write_to_clipboard(gpui::ClipboardItem::new_string("https://example.org".into()));
    w.pick("# Title", "# Title");
    w.keys("secondary-v");
    assert_eq!(w.text(), "# [Title](https://example.org)");
    for (text, picked, why) in [("one\ntwo", "one\ntwo", "a single line"), ("```\ncode\n```\n", "code", "code block")] {
        w.pick(text, picked);
        w.shell.update(w.cx, |s, _| s.toasts.clear());
        w.keys("secondary-k");
        assert_eq!(w.text(), text);
        assert!(w.told(why), "{text:?}: {why}");
    }
}

#[gpui::test]
fn a_link_to_a_note_is_edited_in_place(cx: &mut TestAppContext) {
    let mut w = open(cx, "link-edit", "");
    for (text, target) in [
        ("see [[Other]] here", "Other"),
        ("see [[Other|her]] here", "Other"),
        ("| a |\n| - |\n| [[Other\\|her]] |", "Other"),
        ("see [there](Other.md) here", "Other.md"),
    ] {
        w.pick(text, target);
        w.keys("left secondary-k");
        assert_eq!((w.text().as_str(), w.selected().as_str()), (text, target));
    }
    w.pick("see [[Other|her]] here", "Other");
    w.keys("left secondary-k");
    w.typed("andy");
    w.keys("enter");
    assert_eq!(w.text(), "see [[Andy Clark|her]] here");
}

#[gpui::test]
fn a_link_to_a_heading_that_is_gone_is_told(cx: &mut TestAppContext) {
    let mut w = open(cx, "heading-gone", "# Page\n\n[[Andy Clark#Nothing]]\n");
    let follow = |w: &mut Window, to: &str| {
        w.shell.update(w.cx, |s, _| s.toasts.clear());
        let link = Link::Wiki(to.into());
        w.shell.update_in(w.cx, |s, window, cx| s.follow(&link, window, cx));
        w.settle();
    };
    follow(&mut w, "#Page");
    assert!(!w.told("Page"), "a heading that is there says nothing");
    follow(&mut w, "#Absent");
    assert!(w.told("\"Absent\""));
    follow(&mut w, "#^block");
    assert!(w.told("^block"));
    follow(&mut w, "Andy Clark#Nothing");
    assert!(w.told("\"Nothing\""));
    assert_eq!(
        w.shell.read_with(w.cx, |s, _| s.pane().path.clone()),
        Some(w.root.join("Andy Clark.md")),
        "the note opens"
    );
}
