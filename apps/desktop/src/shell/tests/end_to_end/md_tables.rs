use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let long = "box ".repeat(120);
    let note = format!("start\n\n| A | B |\n| --- | --- |\n| {long}| end |\n\nlater\n");
    let state =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).table_state().unwrap());
    let set_wide = |cx: &mut gpui::VisualTestContext, wide: Wide| {
        shell.update(cx, |s, cx| {
            s.theme = Theme { wide, ..s.theme };
            let theme = s.theme;
            s.pane().editor.update(cx, |e, cx| e.set_theme(theme, cx));
        });
    };
    set_wide(cx, Wide::Column);
    j.load(cx, &note, note.find("end").unwrap());
    let (dx, tall, frame, page, _) = state(cx);
    assert!(dx == px(0.) && tall > 3 && frame.size.width <= page, "{dx:?} {tall} {frame:?} {page:?}");
    let cols = 30;
    let head = format!("|{}\n|{}\n|{}\n", " column |".repeat(cols), " --- |".repeat(cols), " words |".repeat(cols));
    j.load(cx, &head, head.rfind("words").unwrap());
    let (dx, tall, frame, page, _) = state(cx);
    assert!(dx > px(0.) && frame.size.width <= page, "{dx:?} {tall} {frame:?} {page:?}");
    j.load(cx, &head, 0);
    assert_eq!(state(cx).0, px(0.));
    let on_table =
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(head.find("column").unwrap()).unwrap());
    cx.simulate_event(gpui::ScrollEvent {
        position: on_table,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(-90.), px(0.))),
        modifiers: gpui::Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(state(cx).0, px(90.));
    set_wide(cx, Wide::Centered);
    j.load(cx, &note, note.find("end").unwrap());
    let (dx, _, frame, page, view) = state(cx);
    assert!(
        dx == px(0.) && frame.size.width > page && frame.size.width <= view.size.width - px(48.),
        "{dx:?} {frame:?} {page:?} {view:?}"
    );
    assert!(
        (frame.left() - view.left() - (view.size.width - frame.size.width) / 2.).abs() < px(1.),
        "{frame:?} {view:?}"
    );
    let whole = cx.update(|window, _| window.viewport_size());
    for (width, page, zoom) in [
        (420., Page::Normal, 16.),
        (420., Page::Full, 16.),
        (1600., Page::Narrow, 16.),
        (1600., Page::Full, 32.),
        (300., Page::Normal, 32.),
        (1600., Page::Wide, 11.),
    ] {
        cx.simulate_resize(size(px(width), px(600.)));
        shell.update(cx, |s, cx| {
            s.theme = Theme { page, size: zoom, wide: Wide::Centered, ..s.theme };
            let theme = s.theme;
            s.pane().editor.update(cx, |e, cx| e.set_theme(theme, cx));
        });
        j.load(cx, &note, note.find("end").unwrap());
        let (_, _, frame, text, view) = state(cx);
        let what = format!("window {width}, {page:?}, zoom {zoom}: frame {frame:?}, text {text:?}, view {view:?}");
        assert!(
            frame.left() >= view.left() + px(23.) && frame.right() <= view.right() - px(23.)
                || frame.size.width <= text,
            "{what}"
        );
        assert!(text <= (view.size.width - px(48.)).max(px(40.)) && text <= page.measure(zoom).max(px(40.)), "{what}");
        assert!(frame.size.width >= px(40.).min(view.size.width - px(48.)), "{what}");
    }
    cx.simulate_resize(whole);
    shell.update(cx, |s, cx| {
        s.theme = Theme { page: Page::Normal, size: 16., ..s.theme };
        let theme = s.theme;
        s.pane().editor.update(cx, |e, cx| e.set_theme(theme, cx));
    });
    j.load(cx, "| a | b |\n| - | - |\n| c | d |\n", 0);
    let (_, _, frame, page, _) = state(cx);
    assert!(frame.size.width < page / 2., "{frame:?} {page:?}");
    set_wide(cx, Wide::Centered);

    let small = "| Who | Öre |\n| --- | --- |\n| Noë | 31 |\n";
    let paste = |cx: &mut gpui::VisualTestContext, clip: &str| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(clip.to_string()));
        cx.simulate_keystrokes("secondary-v");
    };
    let cell = small.find("Noë").unwrap();
    j.load(cx, small, cell);
    paste(cx, "Zoë\nBob |x");
    assert_eq!(text(cx), "| Who            | Öre |\n| -------------- | --- |\n| Zoë Bob \\|xNoë | 31  |\n");
    j.load(cx, small, cell);
    paste(cx, "x\ty\nz\tw\n");
    assert_eq!(text(cx), "| Who | Öre |\n| --- | --- |\n| x   | y   |\n| z   | w   |\n");
    j.load(cx, small, small.find("31").unwrap());
    paste(cx, "1\t2\t3");
    assert_eq!(text(cx), "| Who | Öre |     |     |\n| --- | --- | --- | --- |\n| Noë | 1   | 2   | 3   |\n");
    j.load(cx, small, cell);
    paste(cx, "| a | b |\n| :-- | --: |\n| c | d |");
    assert_eq!(text(cx), "| Who | Öre |\n| --- | --- |\n| a   | b   |\n| c   | d   |\n");
    j.load(cx, small, cell);
    cx.simulate_keystrokes("shift-right shift-right secondary-x");
    assert_eq!(text(cx), "| Who | Öre |\n| --- | --- |\n| ë   | 31  |\n");

    let clips = [
        "",
        "x",
        "a|b",
        "a\nb",
        "a\tb",
        "a\tb\nc\td\ne\tf",
        "| x | y |\n| - | - |\n| 1 | 2 |",
        "日本語\t😀",
        "  \n",
        "\t\t",
        "line1\r\nline2",
        &"naïve one ".repeat(12),
        "[[a|b]]",
        "`x|y`",
        "\\|",
        "|",
        "||",
        "| ",
        "a\tb\t\n",
        "\n\n\n",
        "| a | b | c | d |",
        "# title\n- list\n> quote",
    ];
    let grid = "| Who | Öre |\n| --- | --- |\n| Noë | 31 |\n| Sam |  |\n";
    let mut cases = 0;
    for at in (0..grid.len()).step_by(2).filter(|&i| grid.is_char_boundary(i)) {
        for clip in clips {
            j.load(cx, grid, at);
            paste(cx, clip);
            let table = text(cx);
            let counts: Vec<usize> = table.lines().map(|l| markdown::cells(l).len()).collect();
            assert!(
                table.lines().all(|l| l.starts_with('|')) && counts.iter().all(|&n| n == counts[0]),
                "{clip:?} pasted at {at}: {table:?}"
            );
            cases += 1;
        }
    }
    assert!(cases > 500);

    let caret = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).caret());
    let t = "| Who | Öre  |\n| --- | ---- |\n| Noë | a\\|b |\n| Sam | 7    |\n";
    let at = |needle: &str| t.find(needle).unwrap();
    j.load(cx, t, at("Noë") + "Noë".len());
    cx.simulate_keystrokes("right");
    assert_eq!(caret(cx), at("a\\|b"));
    cx.simulate_keystrokes("right right");
    assert_eq!(caret(cx), at("a\\|b") + 3);
    cx.simulate_keystrokes("left left");
    assert_eq!(caret(cx), at("a\\|b"));
    cx.simulate_keystrokes("end");
    assert_eq!(caret(cx), at("a\\|b") + 4);
    cx.simulate_keystrokes("right");
    assert_eq!(caret(cx), at("Sam"));
    cx.simulate_keystrokes("home left");
    assert_eq!(caret(cx), at("a\\|b") + 4);
    j.load(cx, t, at("Noë"));
    cx.simulate_keystrokes("left");
    assert_eq!(caret(cx), at("Öre") + "Öre".len(), "the dash row is skipped");
    cx.simulate_keystrokes("down");
    assert!(
        (at("a\\|b")..=at("a\\|b") + 4).contains(&caret(cx)),
        "goes down the column, dashes skipped: {}",
        caret(cx)
    );
    j.load(cx, t, t.len() - 1);
    cx.simulate_keystrokes("end right");
    assert_eq!(caret(cx), t.len());
    j.load(cx, t, at("Noë"));
    cx.simulate_keystrokes("backspace");
    assert_eq!(text(cx), t);
    j.load(cx, t, at("a\\|b") + 3);
    cx.simulate_keystrokes("backspace");
    assert_eq!(text(cx), "| Who | Öre |\n| --- | --- |\n| Noë | ab  |\n| Sam | 7   |\n");
    j.load(cx, t, at("Noë") + "Noë".len());
    cx.simulate_keystrokes("delete");
    assert_eq!(text(cx), t);

    set_wide(cx, Wide::Column);
    let long = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega ".repeat(3);
    let wrapped = format!("| A | B |\n| --- | --- |\n| {long}| end |\n| z | z |\n");
    let start = wrapped.find("alpha").unwrap();
    j.load(cx, &wrapped, start);
    let rows_of = |cx: &mut gpui::VisualTestContext, i: usize| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(i).unwrap())
    };
    let (top, below) = (rows_of(cx, start).y, rows_of(cx, start + 140).y);
    assert!(below > top + px(30.), "the cell wraps: {top:?} {below:?}");
    cx.simulate_keystrokes("down");
    let first = caret(cx);
    assert!(first > start && first < start + 80 && rows_of(cx, first).y > top, "{first}");
    cx.simulate_keystrokes("up");
    let back = caret(cx);
    assert!(back < start + 40 && rows_of(cx, back).y == top);
    let spot = rows_of(cx, start + 140) + gpui::point(px(2.), px(0.));
    cx.simulate_click(spot, gpui::Modifiers::none());
    assert!(caret(cx).abs_diff(start + 140) <= 1, "{} {}", caret(cx), start + 140);
    j.load(cx, t, at("Noë"));
    cx.simulate_keystrokes("shift-right shift-right shift-right shift-right shift-right");
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).selected().to_string()), "Noë | a");

    let hidden = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).hidden_rows());
    let small = "| Who | Öre |\n| --- | --- |\n| Noë | 31  |\n";
    j.load(cx, small, 0);
    assert_eq!(hidden(cx), 1);
    j.load(cx, small, small.find("---").unwrap());
    assert_eq!(hidden(cx), 0);
    j.load(cx, small, small.find("Öre").unwrap());
    cx.simulate_keystrokes("secondary-shift-r");
    assert_eq!(text(cx), "| Who | Öre |\n| --- | --: |\n| Noë | 31  |\n");
    cx.simulate_keystrokes("secondary-shift-e");
    assert_eq!(text(cx), "| Who | Öre |\n| --- | :-: |\n| Noë | 31  |\n");
    cx.simulate_keystrokes("secondary-shift-l");
    assert_eq!(text(cx), "| Who | Öre |\n| --- | :-- |\n| Noë | 31  |\n");

    j.load(cx, "| a |\n| --- |\n| 日本語 |\n", 3);
    cx.simulate_input("x");
    assert_eq!(text(cx), "| ax     |\n| ------ |\n| 日本語 |\n");

    let clip = "| a | b |\n|:--|--:|\n| one wider cell | 2 |";
    let table = "| a              | b   |\n| :------------- | --: |\n| one wider cell | 2   |";
    j.load(cx, "start\n\nlater\n", 7);
    paste(cx, clip);
    assert_eq!(text(cx), format!("start\n\n{table}\n\nlater\n"), "{}", text(cx));
    j.load(cx, "start", 5);
    paste(cx, "Who\tÖre\nNoë\t31\n");
    assert_eq!(text(cx), "start\n\n| Who | Öre |\n| --- | --- |\n| Noë | 31  |", "{}", text(cx));
    j.load(cx, "", 0);
    paste(cx, "\tfn a()\n\t\tx");
    assert_eq!(text(cx), "\tfn a()\n\t\tx");

    let mut seed = std::env::var("STACKS_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x9E3779B97F4A7C15u64);
    let mut roll = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let starts = [
        "| a | b |\n| --- | --- |\n| c | d |\n",
        "start\n\n| 日本語 | 😀 naïve |\n| :-: | --: |\n| a \\| b | `x` **y** |\n\nlater",
        "|\n| a\n| a | b | c\n",
        "| lone |\n",
        "| H1 | H2 |\n| --- | --- |\n| naïvely long text that wraps to the next line in its narrow cell | 1 |\n| | |\n",
        "```\n| not | a table |\n```\n| this | is |\n",
    ];
    let keys = [
        "left",
        "right",
        "up",
        "down",
        "home",
        "end",
        "backspace",
        "delete",
        "tab",
        "shift-tab",
        "enter",
        "shift-left",
        "shift-right",
        "shift-down",
        "shift-up",
        "secondary-left",
        "secondary-right",
        "secondary-z",
        "secondary-shift-z",
        "secondary-backspace",
        "secondary-home",
        "secondary-end",
        "pageup",
        "pagedown",
    ];
    let typed = ["a", "é", "日本", "😀", " ", "|", "\\|", "x y z", "-", ":", "[[n|a]]", "`c|d`"];
    let mut gestures = 0;
    for start in starts {
        for round in 0..3 {
            j.load(cx, start, if round % 2 == 0 { 0 } else { start.len() / 2 });
            for _ in 0..30 {
                let before = text(cx);
                let span = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).span());
                let leaves = {
                    let (a, b) = (
                        before[..span.start].rfind('\n').map_or(0, |i| i + 1),
                        before[span.end..].find('\n').map_or(before.len(), |i| span.end + i),
                    );
                    !span.is_empty() && before[a..b].split('\n').any(|l| !l.trim_start().starts_with('|'))
                };
                let step = match roll(10) {
                    0..=4 => {
                        let key = keys[roll(keys.len())];
                        cx.simulate_keystrokes(key);
                        format!("key {key}")
                    }
                    5..=7 => {
                        let input = typed[roll(typed.len())];
                        cx.simulate_input(input);
                        format!("typed {input:?}")
                    }
                    _ => {
                        let clip = clips[roll(clips.len())];
                        paste(cx, clip);
                        format!("pasted {clip:?}")
                    }
                };
                gestures += 1;
                let (now, at) = (text(cx), caret(cx));
                assert!(at <= now.len() && now.is_char_boundary(at), "cursor {at} in {now:?}");
                cx.run_until_parked();
                let formed = |text: &str| -> Vec<(usize, Vec<usize>)> {
                    let lines: Vec<&str> = text.lines().collect();
                    let is_row = |l: &str| l.trim_start().starts_with('|');
                    let dashes = |l: &str| {
                        markdown::cells(l)
                            .iter()
                            .all(|r| l[r.clone()].contains('-') && l[r.clone()].chars().all(|c| matches!(c, '-' | ':')))
                    };
                    let mut fence = false;
                    let mut found = Vec::new();
                    for (i, l) in lines.iter().enumerate() {
                        fence ^= l.trim_start().starts_with("```");
                        let top = !fence && is_row(l) && (i == 0 || !is_row(lines[i - 1]));
                        if top && lines.get(i + 1).is_some_and(|d| is_row(d) && dashes(d)) {
                            let counts = lines[i..]
                                .iter()
                                .take_while(|l| is_row(l))
                                .map(|l| markdown::cells(l).len())
                                .filter(|&n| n > 0);
                            found.push((i, counts.collect()));
                        }
                    }
                    found
                };
                let steady = |counts: &[usize]| counts.iter().all(|&n| n == counts[0]);
                let was: Vec<usize> = formed(&before).into_iter().filter(|(_, c)| steady(c)).map(|(i, _)| i).collect();
                for (i, counts) in formed(&now) {
                    assert!(
                        steady(&counts) || !was.contains(&i) || leaves || step.ends_with("-z"),
                        "{counts:?} after {step} (cursor {at}, selection {span:?}): {before:?} -> {now:?}"
                    );
                }
            }
        }
    }
    assert!(gestures > 500);

    j.load(cx, "# Title\n\nwords ", "# Title\n\nwords ".len());
    cx.simulate_input("/tags");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("project");
    assert_eq!(text(cx), "---\ntags: [project]\naliases: []\n---\n# Title\n\nwords ");
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("/meta");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("x");
    assert_eq!(text(cx), "---\ntags: [xproject]\naliases: []\n---\n# Title\n\nwords ");

    j.load(cx, "---\na: 1\n", 9);
    assert_eq!(j.kind(cx, 0), Some(markdown::Kind::Rule));
    cx.simulate_input("---");
    cx.run_until_parked();
    assert_eq!(
        (j.kind(cx, 0), j.kind(cx, 4), j.kind(cx, 9)),
        (Some(markdown::Kind::Meta), Some(markdown::Kind::Meta), Some(markdown::Kind::Meta))
    );
}
