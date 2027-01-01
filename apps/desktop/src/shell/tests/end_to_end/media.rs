use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    cx.simulate_keystrokes("secondary-end enter");
    cx.simulate_input("```rust");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("let x = 1;");
    assert!(text(cx).ends_with("```rust\nlet x = 1;\n```"));
    let clipboard = |cx: &mut gpui::VisualTestContext| cx.read_from_clipboard().and_then(|item| item.text());
    cx.simulate_keystrokes("secondary-shift-c");
    assert_eq!(clipboard(cx).as_deref(), Some("let x = 1;"));
    let heading = text(cx).lines().next().unwrap().to_string();
    cx.simulate_keystrokes("secondary-home secondary-shift-c");
    assert!(heading.starts_with("# ") && clipboard(cx).unwrap().starts_with(&heading));
    let button = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).copy_button().unwrap());
    cx.simulate_click(button, gpui::Modifiers::none());
    assert_eq!(clipboard(cx).as_deref(), Some("let x = 1;"));

    {
        use markdown::Kind::Code;
        let is_code = |cx: &mut gpui::VisualTestContext, note: &str, probe: &str| {
            j.kind(cx, note.find(probe).unwrap()) == Some(Code)
        };
        let odd = "a\n```\nx\n```\nb\n```\ny\n```\nc\n```\nz";
        let fences: Vec<usize> = odd.match_indices("```").map(|(i, _)| i).collect();
        for cursor in fences.iter().copied().chain([0, odd.len()]) {
            j.load(cx, odd, cursor);
            let seen = [
                is_code(cx, odd, "x"),
                is_code(cx, odd, "b"),
                is_code(cx, odd, "y"),
                is_code(cx, odd, "c"),
                is_code(cx, odd, "z"),
            ];
            assert_eq!(seen, [true, false, true, false, false], "cursor {cursor}");
        }
        let even = "```\nx\n```\nb\n```\ny\n```";
        for cursor in even.match_indices("```").map(|(i, _)| i) {
            j.load(cx, even, cursor);
            assert_eq!(
                [is_code(cx, even, "x"), is_code(cx, even, "b"), is_code(cx, even, "y")],
                [true, false, true],
                "cursor {cursor}"
            );
        }
        for (note, probe, want) in [
            ("```", "```", false),
            ("```\nafter", "after", false),
            ("a\n  ```\nafter", "after", false),
            ("> ```\n> x\n> ```\ny", "y", false),
            ("- ```\n- x", "x", false),
        ] {
            for cursor in [0, note.find("```").unwrap(), note.len()] {
                j.load(cx, note, cursor);
                assert_eq!(is_code(cx, note, probe), want, "{note:?} at {cursor}");
            }
        }
        let note = "a\n\n```\nx\n```\nb";
        j.load(cx, note, 2);
        cx.simulate_input("```");
        assert_eq!(text(cx), "a\n```\n```\nx\n```\nb");
        let here = text(cx);
        assert_eq!(j.kind(cx, here.find("x").unwrap()), Some(Code), "the block under the typed fence stays code");
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(text(cx), note);
        let here = text(cx);
        assert_eq!(j.kind(cx, here.find("x").unwrap()), Some(Code));
    }

    for (note, probe) in [
        ("*ab中文cd*", "中"),
        ("`ab漢字cd`", "漢"),
        ("```\nab漢字cd\n```", "漢"),
        ("# ab中文cd", "中"),
        ("> ab中文cd", "中"),
        ("| a |\n| - |\n| *ab한글cd* |", "한"),
        ("*かな😀*", "か"),
        ("***ab中文cd***", "中"),
    ] {
        j.load(cx, note, 0);
        let x = |cx: &mut gpui::VisualTestContext, i: usize| {
            shell.read_with(cx, |s, cx| f32::from(s.pane().editor.read(cx).point_of(i).unwrap().x))
        };
        let at = note.find(probe).unwrap();
        let (letter, cjk) = (x(cx, at) - x(cx, at - 1), x(cx, at + probe.len()) - x(cx, at));
        assert!(letter > 0. && cjk > 0., "{note:?}: a letter {letter}, a wide character {cjk}");
        let mut last = f32::MIN;
        let end = note[at..].find('\n').map_or(note.len(), |n| at + n);
        for (i, _) in note[..end].char_indices().skip_while(|(i, _)| *i < at - 1) {
            let here = x(cx, i);
            assert!(here >= last, "{note:?}: {i} at {here} after {last}");
            last = here;
        }
        j.load(cx, note, at);
        cx.simulate_keystrokes("shift-right");
        assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).selected().to_string()), probe, "{note:?}");
        cx.simulate_input("z");
        assert!(text(cx).contains('z'), "{note:?} -> {:?}", text(cx));
        assert!(!text(cx).contains(probe) || note.matches(probe).count() > 1, "{note:?} -> {:?}", text(cx));
    }

    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20"/></svg>"#;
    fs::write(root.join("café.svg"), svg).unwrap();
    cx.simulate_keystrokes("secondary-end enter");
    cx.simulate_input("a -> b ![](café.svg)");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_input("end");
    cx.run_until_parked();
    let (signs, image) = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).decorations("a -> b"));
    assert_eq!((signs, image), (1, Some((40., 20.))));
    assert!(text(cx).ends_with("a -> b ![](café.svg)\nend"));

    let image = gpui::Image::from_bytes(gpui::ImageFormat::Svg, svg.as_bytes().to_vec());
    cx.write_to_clipboard(ClipboardItem::new_image(&image));
    cx.simulate_keystrokes("enter secondary-v");
    let note = text(cx);
    let pasted = note.rsplit_once("![](").unwrap().1.trim_end_matches(')');
    assert!(pasted.starts_with("image-") && pasted.ends_with(".svg"));
    assert_eq!(fs::read_to_string(root.join(pasted)).unwrap(), svg);

    cx.simulate_keystrokes("enter");
    cx.simulate_input("```mermaid");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("flowchart LR");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("A --> B");
    cx.simulate_keystrokes("secondary-end enter");
    cx.simulate_input("with $x^2$");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_input("end");
    cx.run_until_parked();
    let figures = shell.read_with(cx, |s, cx| {
        let editor = s.pane().editor.read(cx);
        ["![](image-", "```\nwith", "with $x^2$"].map(|line| editor.decorations(line).1.is_some())
    });
    assert_eq!(figures, [true, true, true]);

    watch(cx);
    cx.simulate_keystrokes("secondary-g");
    cx.run_until_parked();
    let (images, notes, nodes) =
        shell.read_with(cx, |s, cx| (s.images.len(), s.notes.len(), s.graph.read(cx).size().0));
    assert_eq!((images, nodes), (2, notes + 2));
    fs::write(root.join("alone.svg"), svg).unwrap();
    watch(cx);
    assert_eq!(shell.read_with(cx, |s, cx| s.graph.read(cx).size().0), notes + 3);
    let note = shell.read_with(cx, |s, _| s.pane().path.clone().unwrap());
    shell.update_in(cx, |s, window, cx| s.preview_note(&root.join("café.svg"), window, cx));
    assert_eq!(
        shell.read_with(cx, |s, _| (s.pane().file_path().cloned(), s.pane().path.clone())),
        (Some(root.join("café.svg")), None)
    );
    shell.update_in(cx, |s, window, cx| {
        s.preview_note(&note, window, cx);
        assert_eq!(s.pane().file_path(), None);
        s.preview_note(&root.join("café.svg"), window, cx);
        s.focus_pane(s.active, window, cx);
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.pane().file_path().cloned()), Some(root.join("café.svg")));
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(shell.read_with(cx, |s, _| (s.pane().file_path().cloned(), s.pane().path.clone())), (None, Some(note)));
    assert!(text(cx).ends_with("end"));

    let drawio = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="120" style="background: light-dark(#fff, #121212)"><rect width="400" height="120" style="fill: light-dark(#ffffff, #121212)"/><switch><foreignObject width="100%" height="100%" requiredFeatures="http://www.w3.org/TR/SVG11/feature#Extensibility"><div xmlns="http://www.w3.org/1999/xhtml" style="display: flex; align-items: unsafe center; justify-content: unsafe center; width: 200px; height: 1px; padding-top: 60px; margin-left: 100px;"><div style="text-align: center;"><div style="display: inline-block; font-size: 12px; color: light-dark(#000, #fff); white-space: normal;"><b>Café</b><br/>text</div></div></div></foreignObject><text x="200" y="64">Text is not SVG - cannot display</text></switch></svg>"##;
    fs::write(root.join("drawio.svg"), drawio).unwrap();
    fs::write(root.join("broken.svg"), "<svg not closed").unwrap();
    cx.simulate_keystrokes("secondary-end enter");
    cx.simulate_input("![](drawio.svg)");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("![](broken.svg)");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_input("end");
    cx.run_until_parked();
    let seen = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            let editor = s.pane().editor.read(cx);
            (editor.decorations("![](drawio").1, editor.decorations("![](broken").1, editor.figure_count())
        })
    };
    let (drawn, broken, (count, waiting)) = seen(cx);
    assert_eq!((drawn, broken, waiting), (Some((400., 120.)), None, 0));
    for name in ["Stacks Dark", "Stacks Light", "Stacks Dark", "Stacks Light", "Stacks Dark"] {
        shell.update_in(cx, |s, window, cx| {
            s.prefs.theme = name.into();
            s.restyle(window, cx);
        });
        cx.simulate_input("x");
        cx.simulate_keystrokes("backspace");
        assert_eq!(seen(cx).0, Some((400., 120.)), "the figure stays in place while it is redrawn");
    }
    cx.run_until_parked();
    cx.simulate_input("x");
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert_eq!(seen(cx), (Some((400., 120.)), None, (count, 0)), "no extra figure or drawing");

    let note = shell.read_with(cx, |s, _| s.pane().path.clone().unwrap());
    shell.update_in(cx, |s, window, cx| {
        s.preview_note(&root.join("drawio.svg"), window, cx);
        s.focus_pane(s.active, window, cx);
    });
    let settle = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
        }
        cx.run_until_parked();
    };
    settle(cx);
    let viewer =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().viewer().map(|v| v.read(cx).state()));
    let (loaded, failed, fit, _) = viewer(cx).unwrap();
    assert!(loaded && !failed && fit > 0. && fit <= 1., "{:?}", viewer(cx));
    cx.simulate_keystrokes("secondary-=");
    assert!((viewer(cx).unwrap().2 - fit * 1.25).abs() < 1e-4);
    cx.simulate_keystrokes("secondary-0");
    settle(cx);
    assert_eq!(viewer(cx).unwrap().2, fit);
    cx.simulate_keystrokes("secondary-w");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().file().is_none()
        && s.pane().viewer().is_none()
        && s.pane().path.as_ref() == Some(&note)));
    let button = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).view_button("```mermaid")).unwrap();
    cx.simulate_click(button, gpui::Modifiers::none());
    settle(cx);
    let figure =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().figure().map(|f| f.read(cx).state()));
    let (loaded, failed, fit, _) = figure(cx).unwrap();
    assert!(loaded && !failed && fit > 0., "{:?}", figure(cx));
    assert!(text(cx).contains("```mermaid\nflowchart LR"), "the note did not move");
    cx.simulate_keystrokes("+");
    assert!((figure(cx).unwrap().2 - fit * 1.25).abs() < 1e-4);
    cx.simulate_keystrokes("- 0");
    settle(cx);
    assert_eq!(figure(cx).unwrap().2, fit);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().figure().is_none()));
    shell.update_in(cx, |s, window, cx| {
        s.preview_note(&root.join("broken.svg"), window, cx);
        s.focus_pane(s.active, window, cx);
    });
    settle(cx);
    assert_eq!(viewer(cx).map(|v| (v.0, v.1)), Some((false, true)));
    shell.update_in(cx, |s, window, cx| s.preview_note(&note, window, cx));
    cx.run_until_parked();
}
