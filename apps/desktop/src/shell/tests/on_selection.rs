//! Links and comments put on a selection: whatever was selected, the line keeps its marker, and a refusal is told.

use super::properties::{Window, open};
use super::*;

impl Window<'_> {
    /// The note is `text`, `picked` (its first occurrence) selected.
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
        ("# Titre\n\nfin", "# Titre", "# {==Titre==}{>>vu<<}\n\nfin"),
        ("- un mot\n- deux", "- un mot", "- {==un mot==}{>>vu<<}\n- deux"),
        ("- [ ] faire", "- [ ] faire", "- [ ] {==faire==}{>>vu<<}"),
        ("> cité\n> suite", "> cité\n> suite", "> {==cité==}{>>vu<<}\n> suite"),
        ("> [!NOTE]\n> Le texte", "> [!NOTE]\n> Le texte", "> [!NOTE]\n> {==Le texte==}{>>vu<<}"),
        ("> [!NOTE] Son titre", "titre", "> [!NOTE] Son {==titre==}{>>vu<<}"),
        ("> [!TIP]- Titre\n> corps", "> [!TIP]- Titre", "> [!TIP]- {==Titre==}{>>vu<<}\n> corps"),
        ("un\ndeux\ntrois", "un\ndeux", "{==un==}{>>vu<<}\ndeux\ntrois"),
        ("a {==b==}{>>c<<}\nd", "a {==b==}{>>c<<}\nd", "a {==b==}{>>c<<}\n{==d==}{>>vu<<}"),
        // Right after a comment, another text: that comment is not what is meant.
        ("{==b==}{>>c<<}mot", "mot", "{==b==}{>>c<<}{==mot==}{>>vu<<}"),
    ] {
        w.pick(text, picked);
        w.keys("secondary-shift-m");
        w.typed("vu");
        assert_eq!(w.text(), with, "{text:?}");
    }
}

#[gpui::test]
fn a_comment_that_cannot_be_is_told(cx: &mut TestAppContext) {
    let mut w = open(cx, "comment-refused", "");
    for (text, picked, why) in [
        ("```\ncode\n```\nfin", "code", "bloc de code"),
        ("```\ncode\n```\nfin", "```\ncode\n```", "bloc de code"),
        ("a\n\nb", "\n", "Rien à commenter"),
        ("un {==mot==}{>>dit<<} ici", "un {==mot==}{>>dit<<} ici", "déjà un commentaire"),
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
        ("# Titre\n\nfin", "# Titre", "# [Titre]()\n\nfin"),
        ("- [ ] faire ça", "- [ ] faire ça", "- [ ] [faire ça]()"),
    ] {
        w.pick(text, picked);
        w.keys("secondary-k");
        assert_eq!(w.text(), with);
    }
    // An address pasted over the whole line, the same.
    w.cx.write_to_clipboard(gpui::ClipboardItem::new_string("https://exemple.org".into()));
    w.pick("# Titre", "# Titre");
    w.keys("secondary-v");
    assert_eq!(w.text(), "# [Titre](https://exemple.org)");
    // Over several lines, or in code, there is no link to make: it is told.
    for (text, picked, why) in
        [("un\ndeux", "un\ndeux", "une seule ligne"), ("```\ncode\n```\n", "code", "bloc de code")]
    {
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
        ("voir [[Autre]] ici", "Autre"),
        ("voir [[Autre|elle]] ici", "Autre"),
        ("| a |\n| - |\n| [[Autre\\|elle]] |", "Autre"),
        ("voir [là](Autre.md) ici", "Autre.md"),
    ] {
        w.pick(text, target);
        w.keys("left secondary-k");
        assert_eq!((w.text().as_str(), w.selected().as_str()), (text, target));
    }
    // Another note chosen in the list: the name shown stays.
    w.pick("voir [[Autre|elle]] ici", "Autre");
    w.keys("left secondary-k");
    w.typed("andy");
    w.keys("enter");
    assert_eq!(w.text(), "voir [[Andy Clark|elle]] ici");
}

#[gpui::test]
fn a_link_to_a_heading_that_is_gone_is_told(cx: &mut TestAppContext) {
    let mut w = open(cx, "heading-gone", "# Fiche\n\n[[Autre#Rien]]\n");
    let follow = |w: &mut Window, to: &str| {
        w.shell.update(w.cx, |s, _| s.toasts.clear());
        let link = Link::Wiki(to.into());
        w.shell.update_in(w.cx, |s, window, cx| s.follow(&link, window, cx));
        w.settle();
    };
    follow(&mut w, "#Fiche");
    assert!(!w.told("Fiche"), "a heading that is there says nothing");
    follow(&mut w, "#Absent");
    assert!(w.told("« Absent »"));
    follow(&mut w, "#^bloc");
    assert!(w.told("^bloc"));
    follow(&mut w, "Autre#Rien");
    assert!(w.told("« Rien »"));
    assert_eq!(w.shell.read_with(w.cx, |s, _| s.pane().path.clone()), Some(w.root.join("Autre.md")), "the note opens");
}
