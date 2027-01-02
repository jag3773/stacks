use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let lines = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).block_lines());
    let of = |lines: &[(usize, bool, bool, f32, f32)], at: usize| *lines.iter().find(|l| l.0 == at).unwrap();
    let note = "```rust\nlet a = 1;\n```\n\n> [!NOTE]\n> one\n> two\n```\nx\n```\n> [!TIP]\n> alone\n> [!WARNING]\n> other\n\n> plain\n\n```\ntwo\n```\n\n```\n";
    j.load(cx, note, 0);
    let l = lines(cx);
    let at = |s: &str| note.find(s).unwrap();
    let room = l[0].3;
    assert!(room > 0., "{l:?}");
    assert_eq!(of(&l, 0), (0, true, false, room, 0.));
    assert_eq!(of(&l, at("let")), (at("let"), false, false, 0., 0.));
    assert_eq!(of(&l, at("```\n\n> [!NOTE]")), (at("```\n\n> [!NOTE]"), false, true, 0., room));
    assert_eq!(of(&l, at("> [!NOTE]")), (at("> [!NOTE]"), true, false, room, 0.));
    assert_eq!(of(&l, at("> one")), (at("> one"), false, false, 0., 0.));
    assert_eq!(of(&l, at("> two")), (at("> two"), false, true, 0., room));
    assert!(of(&l, at("```\nx")).1);
    assert_eq!(of(&l, at("> alone")), (at("> alone"), false, true, 0., room));
    assert_eq!(of(&l, at("> [!WARNING]")), (at("> [!WARNING]"), true, false, room, 0.));
    assert_eq!(of(&l, at("> plain")), (at("> plain"), true, true, 0., 0.));
    let orphan = note.rfind("```").unwrap();
    assert_eq!(of(&l, orphan), (orphan, true, true, room, room));
    for note in ["```\nx\n```", "```\n```\n", "> [!NOTE]", "> [!NOTE]\n> a", "> a\n> b\n> c"] {
        j.load(cx, note, 0);
        let l = lines(cx);
        assert!(l.first().unwrap().1 && l.last().unwrap().2, "{note:?}: {l:?}");
        assert_eq!(l.iter().filter(|l| l.1).count(), 1, "{note:?}: {l:?}");
        assert_eq!(l.iter().filter(|l| l.2).count(), 1, "{note:?}: {l:?}");
    }
    let note = "before\n\n```rust\nend\n```\n\n> [!NOTE]\n> end\n\nafter\n";
    for inside in [false, true] {
        j.load(cx, note, if inside { note.find("end").unwrap() } else { 0 });
        shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
        cx.run_until_parked();
        for target in [
            note.find("rust").unwrap(),
            note.find("```\n\n> ").unwrap(),
            note.find("NOTE").unwrap(),
            note.rfind("end").unwrap(),
        ] {
            let p = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(target).unwrap());
            cx.simulate_click(p + point(px(1.), px(0.)), gpui::Modifiers::none());
            let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
            assert_eq!(caret, target, "inside {inside}, click on byte {target}");
        }
    }
}

pub(super) fn headings(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let note = "# one\n\n## two\n### three\n#### four\n##### five\n###### six\n####### seven\n#tag\n## \n# Éa\n";
    j.load(cx, note, 0);
    let rows = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).heading_rows());
    let at = |s: &str| note.find(s).unwrap();
    let found: Vec<(usize, u8)> = rows.iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(
        found,
        [
            (0, 1),
            (at("## two"), 2),
            (at("### three"), 3),
            (at("#### four"), 4),
            (at("##### five"), 5),
            (at("###### six"), 6),
            (at("## \n"), 2),
            (at("# Éa"), 1)
        ]
    );
    let lh = |n: u8| rows.iter().find(|r| r.1 == n).unwrap().3;
    assert!(lh(1) > lh(2) && lh(2) > lh(3) && lh(3) > lh(4) && lh(4) > lh(5) && lh(5) == lh(6), "{rows:?}");
    let pad = |n: u8| rows.iter().rfind(|r| r.1 == n).unwrap().2;
    assert_eq!(rows[0].2, 0.);
    assert!(pad(1) == pad(2) && pad(2) > pad(3) && pad(3) == pad(6) && pad(6) > 0., "{rows:?}");
    shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
    cx.run_until_parked();
    for target in [
        "# one",
        "one",
        "## two",
        "two",
        "### three",
        "three",
        "#### four",
        "four",
        "##### five",
        "five",
        "###### six",
        "six",
        "Éa",
    ] {
        let start = if target.starts_with('#') { at(target) } else { note[..].rfind(target).unwrap() };
        let p = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(start).unwrap());
        cx.simulate_click(p + point(px(1.), px(1.)), gpui::Modifiers::none());
        let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
        assert_eq!(caret, start, "click on {target:?}");
    }
}

pub(super) fn tags(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let long = format!("#{}", "map".repeat(60));
    let note = format!(
        "An #tag or #four/three, {long} then the rest {} #end\n\n- list #item\n\n> [!TIP]\n> advice #trick\n\n| a | b #c |\n|---|---|\n| #d | e |\n\n`#code` and ##x\n",
        "pretty long so this café line wraps ".repeat(4)
    );
    let plain = note.replace(" #", " x").replace("| #", "| x").replace("\n\n#", "\n\nx");
    assert_eq!(plain.len(), note.len());
    let geometry = |cx: &mut gpui::VisualTestContext, text: &str| {
        j.load(cx, text, 0);
        shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
        cx.run_until_parked();
        shell.read_with(cx, |s, cx| {
            let editor = s.pane().editor.read(cx);
            (0..=text.len()).filter(|i| text.is_char_boundary(*i)).map(|i| editor.point_of(i)).collect::<Vec<_>>()
        })
    };
    let (with, without) = (geometry(cx, &note), geometry(cx, &plain));
    let pairs = with.iter().zip(&without).filter(|(a, b)| a != b).count();
    assert_eq!(pairs, 0, "{pairs} byte positions moved because of tags");
    let at = note.find(&long).unwrap();
    let (first, last) = (with[at].unwrap(), with[at + long.len() - 1].unwrap());
    assert!(last.y > first.y, "the long tag is not wrapped: {first:?} {last:?}");
    j.load(cx, &note, 0);
    shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
    cx.run_until_parked();
    for target in [
        note.find("#tag").unwrap(),
        note.find("#end").unwrap() + 2,
        at + 90,
        note.find("#item").unwrap() + 1,
        note.find("#trick").unwrap(),
    ] {
        let p = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(target).unwrap());
        cx.simulate_click(p + point(px(1.), px(0.)), gpui::Modifiers::none());
        let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
        assert_eq!(caret, target, "click on byte {target}");
    }
}
