use super::*;
use platform::config;

pub(super) const GESTURE: Duration = Duration::from_secs(5);
const OPENING: Duration = Duration::from_secs(60);

pub(super) fn within(what: &str, took: Duration, ceiling: Duration) {
    println!("{what}: {took:?} (ceiling {ceiling:?})");
    assert!(took <= ceiling, "{what}: {took:?} is over {ceiling:?}");
}

fn spread(what: &str, sorted: &[Duration]) {
    within(&format!("{what}, median"), sorted[sorted.len() / 2], GESTURE);
    within(&format!("{what}, worst"), *sorted.last().unwrap(), GESTURE * 2);
}

fn skipped(var: &str) {
    println!("skipped: set {var} to run this measurement");
}

#[gpui::test]
#[ignore]
fn sheet_fuzz(cx: &mut TestAppContext) {
    let Ok(from) = std::env::var("STACKS_CSV_DIR") else { return skipped("STACKS_CSV_DIR") };
    let root = TempDir::new("fuzz");
    let _config = isolated_config(&root);
    let mut files = Vec::new();
    for entry in fs::read_dir(&from).unwrap().flatten() {
        let to = root.join(entry.file_name());
        fs::copy(entry.path(), &to).unwrap();
        if vault::is_table(&to) {
            files.push(to);
        }
    }
    files.sort();
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let keys = "left right up down shift-left shift-right shift-up shift-down pageup pagedown home end secondary-home secondary-end secondary-up secondary-down tab shift-tab enter f2 escape backspace delete secondary-c secondary-x secondary-v secondary-a secondary-z secondary-shift-z secondary-enter secondary-shift-enter secondary-delete".split(' ').collect::<Vec<_>>();
    let texts = ["a", "é", "x y", "€", "☃", "😀e\u{301}", ",", "\"", "12"];
    for file in files {
        let start = Instant::now();
        shell.update_in(cx, |s, window, cx| {
            s.open_note(&file, cx);
            if let Some(sheet) = s.shown_sheet() {
                window.focus(&sheet.focus_handle(cx), cx);
            }
        });
        cx.run_until_parked();
        within(&format!("{:?}: opening + display", file.file_name().unwrap()), start.elapsed(), OPENING);
        let sheet = shell.read_with(cx, |s, _| s.shown_sheet().expect("table shown"));
        let mut worst = Duration::ZERO;
        for step in 0..600 {
            let begin = Instant::now();
            match next(10) {
                0..=4 => cx.simulate_keystrokes(keys[next(keys.len())]),
                5 | 6 => cx.simulate_input(texts[next(texts.len())]),
                7 => {
                    let at = point(px(330. + next(520) as f32), px(60. + next(640) as f32));
                    let mods = if next(2) == 0 { gpui::Modifiers::none() } else { gpui::Modifiers::shift() };
                    cx.simulate_mouse_down(at, gpui::MouseButton::Left, mods);
                    let to = point(px(330. + next(520) as f32), px(60. + next(640) as f32));
                    cx.simulate_mouse_move(to, gpui::MouseButton::Left, mods);
                    cx.simulate_mouse_up(to, gpui::MouseButton::Left, mods);
                }
                8 => cx.simulate_event(gpui::ScrollEvent {
                    position: point(px(700.), px(300.)),
                    delta: gpui::ScrollDelta::Pixels(point(px(next(200) as f32 - 100.), px(next(4000) as f32 - 2000.))),
                    ..Default::default()
                }),
                _ => match next(5) {
                    0 => sheet.update(cx, |s, cx| s.toggle_header(cx)),
                    1 => sheet.update(cx, |s, cx| s.copy_as(table::Style::Json, cx)),
                    2 => sheet.update(cx, |s, cx| {
                        s.reformat(Some(table::Format { delimiter: table::DELIMITERS[next(6)], ..s.format() }), cx)
                    }),
                    3 => sheet.update(cx, |s, cx| s.export(table::Style::Markdown, cx)),
                    _ => sheet.update(cx, |s, cx| {
                        s.reformat(Some(table::Format { encoding: table::Encoding::ALL[next(6)], ..s.format() }), cx)
                    }),
                },
            }
            cx.run_until_parked();
            worst = worst.max(begin.elapsed());
            assert!(step < 10_000);
        }
        within("   slowest gesture", worst, OPENING);
    }
}

#[gpui::test]
#[ignore]
fn sheet_convert(cx: &mut TestAppContext) {
    let Ok(from) = std::env::var("STACKS_CSV") else { return skipped("STACKS_CSV") };
    let root = TempDir::new("convert");
    let _config = isolated_config(&root);
    let file = root.join("gros.csv");
    fs::copy(&from, &file).unwrap();
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    let start = Instant::now();
    shell.update_in(cx, |s, window, cx| {
        s.open_note(&file, cx);
        window.focus(&s.shown_sheet().unwrap().focus_handle(cx), cx);
    });
    cx.run_until_parked();
    within(&format!("opening {from}"), start.elapsed(), OPENING);
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap());
    cx.simulate_keystrokes("secondary-a");
    for (name, style) in [
        ("TSV", table::Style::Tsv),
        ("CSV", table::Style::Csv(b',')),
        ("Markdown", table::Style::Markdown),
        ("JSON", table::Style::Json),
    ] {
        let start = Instant::now();
        sheet.update(cx, |s, cx| s.copy_as(style, cx));
        let copied = start.elapsed();
        let len = cx.read_from_clipboard().and_then(|c| c.text()).map_or(0, |t| t.len());
        let start = Instant::now();
        sheet.update(cx, |s, cx| s.export(style, cx));
        cx.run_until_parked();
        println!("{name:9} copy {copied:?} ({} MB) · export {:?}", len >> 20, start.elapsed());
    }
    let exported = root.join(format!("gros{}.md", tr(" (selection)", " (sélection)")));
    println!("exported note: {} MB", fs::metadata(&exported).map_or(0, |m| m.len()) >> 20);
    let start = Instant::now();
    shell.update(cx, |s, cx| {
        let (notes, dirs, images) = vault::rescan(&root, &[]);
        s.sync(notes, dirs, images, cx);
    });
    println!("rescan of the vault with this note: {:?}", start.elapsed());
    let start = Instant::now();
    shell.update_in(cx, |s, window, cx| {
        s.open_note(&exported, cx);
        window.focus(&s.pane().editor.focus_handle(cx), cx);
    });
    cx.run_until_parked();
    within("opening the Markdown note", start.elapsed(), OPENING);
    let start = Instant::now();
    cx.simulate_input("a");
    cx.run_until_parked();
    within("one keystroke inside", start.elapsed(), GESTURE);
    let start = Instant::now();
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    within("down arrow inside", start.elapsed(), GESTURE);
    let tsv: String = (0..300_000).map(|i| format!("{i}\tProduit {}\t{}\n", i % 977, i % 99)).collect();
    cx.write_to_clipboard(ClipboardItem::new_string(tsv));
    shell.update_in(cx, |s, window, cx| {
        s.new_note(String::new(), cx);
        window.focus(&s.pane().editor.focus_handle(cx), cx);
    });
    let start = Instant::now();
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    within("pasting 300,000 TSV lines into a note", start.elapsed(), OPENING);
    for what in ["a", "down", "up", "enter"] {
        let start = Instant::now();
        if what.len() == 1 {
            cx.simulate_input(what)
        } else {
            cx.simulate_keystrokes(what)
        }
        cx.run_until_parked();
        within(&format!("   in the pasted note, {what:6}"), start.elapsed(), GESTURE);
    }
}

#[gpui::test]
#[ignore]
fn md_table_scale(cx: &mut TestAppContext) {
    crate::views::editor::MEASURING.store(true, std::sync::atomic::Ordering::Relaxed);
    let root = TempDir::new("mdscale");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    for n in std::env::var("STACKS_ROWS").ok().map_or(vec![500usize, 1000, 2000, 5000, 10000, 20000, 50000], |v| {
        v.split(',').filter_map(|n| n.parse().ok()).collect()
    }) {
        let last = |i: usize| {
            if std::env::var("STACKS_FORMULAS").is_ok() { "=sum(above)".to_string() } else { format!("note, {i}") }
        };
        let rows: String =
            (0..n).map(|i| format!("| {i} | Produit {} | {} | FR | {} |\n", i % 977, i % 99, last(i))).collect();
        let file = root.join(format!("t{n}.md"));
        let notes = if std::env::var("STACKS_COMMENTS").is_ok() {
            "\n{>>Row \"0\": a<<}\n\n{>>Column \"id\": b<<}\n\n{>>Table: c<<}\n"
        } else {
            ""
        };
        fs::write(
            &file,
            format!("| id | produit | qte | pays | commentaire |\n| --- | --- | --- | --- | --- |\n{rows}{notes}"),
        )
        .unwrap();
        let start = Instant::now();
        shell.update_in(cx, |s, window, cx| {
            s.open_note(&file, cx);
            window.focus(&s.pane().editor.focus_handle(cx), cx);
        });
        cx.run_until_parked();
        let opened = start.elapsed();
        shell.update(cx, |s, cx| {
            s.pane().editor.update(cx, |e, cx| {
                let at = e.text().len() / 2;
                e.place_cursor(at, cx)
            })
        });
        cx.run_until_parked();
        let start = Instant::now();
        cx.simulate_input("a");
        cx.run_until_parked();
        within(&format!("{n:6} lines: opening"), opened, OPENING);
        within("         one keystroke", start.elapsed(), GESTURE);
        let start = Instant::now();
        for _ in 0..20 {
            cx.simulate_event(gpui::ScrollEvent {
                position: point(px(700.), px(300.)),
                delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-40.))),
                ..Default::default()
            });
            cx.run_until_parked();
        }
        within("         scrolling, per gesture", start.elapsed() / 20, GESTURE);
        if std::env::var("STACKS_TYPING").is_ok() {
            let start = Instant::now();
            for _ in 0..30 {
                cx.simulate_input("a");
                cx.run_until_parked();
            }
            println!("         30 keystrokes in a row: {:?} per keystroke", start.elapsed() / 30);
            let start = Instant::now();
            for _ in 0..30 {
                cx.simulate_input(" ");
                cx.run_until_parked();
            }
            println!("         30 spaces in a row: {:?} per space", start.elapsed() / 30);
            let start = Instant::now();
            cx.simulate_keystrokes("secondary-z");
            cx.run_until_parked();
            println!("         undo: {:?}", start.elapsed());
            let start = Instant::now();
            shell.update(cx, |s, cx| s.flush(cx));
            println!(
                "         saving the note ({} MB): {:?}",
                fs::metadata(&file).map_or(0, |m| m.len()) >> 20,
                start.elapsed()
            );
        }
    }
}

#[gpui::test]
#[ignore]
fn profile_typing(cx: &mut TestAppContext) {
    crate::views::editor::MEASURING.store(true, std::sync::atomic::Ordering::Relaxed);
    let root = TempDir::new("profile");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    let lines = std::env::var("STACKS_PROFILE_LINES").ok().and_then(|n| n.parse().ok()).unwrap_or(5000);
    let big: String = if std::env::var("STACKS_PROFILE_TABLE").is_ok() {
        let rows: String = (0..lines)
            .map(|j| {
                format!(
                    "| Ligne {j} | texte moyen avec **gras** et `code` {j} | {}| [[Note {}]] | x | y |\n",
                    "mot ".repeat(j % 30),
                    j
                )
            })
            .collect();
        format!("| A | B | C | D | E | F |\n| --- | --- | --- | --- | --- | --- |\n{rows}")
    } else {
        (0..lines)
            .map(|j| format!("Ligne {j} avec **gras**, `code`, [[Note {}]] et #tag{} -> fin.\n", j % 2000, j % 12))
            .collect()
    };
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load(format!("# Grosse\n\n{big}"), 100, cx)));
    cx.run_until_parked();
    let start = Instant::now();
    for _ in 0..300 {
        cx.simulate_input("a");
        cx.run_until_parked();
    }
    within("300 keystrokes in a row", start.elapsed(), GESTURE * 60);
    println!(
        "layouts (full, reused, in a big table): {:?}",
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).layouts())
    );
}

pub(super) fn synthetic_vault(root: &Path, notes: usize) {
    for i in 0..notes {
        let dir = root.join(format!("d{}", i % 40));
        fs::create_dir_all(&dir).unwrap();
        let body: String =
            (0..30).map(|j| format!("Ligne {j} vers [[Note {}]] #tag{}\n", (i + j) % notes, j % 12)).collect();
        fs::write(dir.join(format!("Note {i}.md")), format!("# Note {i}\n\n{body}")).unwrap();
    }
    let big: String = (0..5000)
        .map(|j| format!("Ligne {j} avec **gras**, `code`, [[Note {}]] et #tag{} -> fin.\n", j % notes, j % 12))
        .collect();
    fs::write(root.join("Grosse.md"), format!("# Grosse\n\n{big}")).unwrap();
}

fn resident_mb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let kb: u64 =
        status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.trim().trim_end_matches("kB").trim().parse().ok()?;
    Some(kb / 1024)
}

#[gpui::test]
#[ignore]
fn bench_scale(cx: &mut TestAppContext) {
    crate::views::editor::MEASURING.store(true, std::sync::atomic::Ordering::Relaxed);
    let sizes: Vec<usize> = std::env::var("STACKS_BENCH_NOTES")
        .map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_else(|_| vec![1000, 5000, 20000]);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let ms = |d: Duration| format!("{:.1}", d.as_secs_f64() * 1000.);
    let mut rows = Vec::new();
    for notes in sizes {
        let root = TempDir::new(&format!("scale-{notes}"));
        synthetic_vault(&root, notes);
        let _config = isolated_config(&root);
        config::keep(config::File::Layout, "tree split 260 0");

        let start = Instant::now();
        let scanned = vault::rescan(&root, &[]);
        let scan = start.elapsed();
        let start = Instant::now();
        let again = vault::rescan(&root, &scanned.0);
        let rescan = start.elapsed();
        assert_eq!(again.0.len(), notes + 1);
        let start = Instant::now();
        vault::fingerprint(&root);
        let fingerprint = start.elapsed();

        let start = Instant::now();
        let (shell, cx) = cx.add_window_view({
            let root = root.clone();
            |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
        });
        cx.run_until_parked();
        let startup = start.elapsed();
        let start = Instant::now();
        shell.update(cx, |s, cx| s.open_note(&root.join("Grosse.md"), cx));
        cx.run_until_parked();
        let open = start.elapsed();
        let start = Instant::now();
        for _ in 0..20 {
            cx.simulate_input("a");
            cx.run_until_parked();
        }
        let typing = start.elapsed() / 20;
        let memory = resident_mb().map_or("?".into(), |m| m.to_string());
        let start = Instant::now();
        shell.update(cx, |s, cx| s.flush(cx));
        let saved = start.elapsed();
        let start = Instant::now();
        shell.update_in(cx, |s, window, cx| s.show_palette("", window, cx));
        let shown = start.elapsed();
        cx.run_until_parked();
        let palette = start.elapsed();
        let start = Instant::now();
        cx.simulate_input("n");
        cx.run_until_parked();
        let letter = start.elapsed();
        let start = Instant::now();
        cx.simulate_input("zzyzx");
        cx.run_until_parked();
        let absent = start.elapsed() / 5;
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        fs::write(root.join("d0").join("Surprise.md"), "# Surprise\n\n[[Note 1]]\n").unwrap();
        let start = Instant::now();
        let known = shell.read_with(cx, |s, _| s.notes.clone());
        let copy = start.elapsed();
        let (found, dirs, images) = vault::rescan(&root, &known);
        let start = Instant::now();
        shell.update(cx, |s, cx| s.sync(found, dirs, images, cx));
        let synced = start.elapsed();
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        let outside = copy + start.elapsed();
        let _ = synced;
        for (what, took, ceiling) in [
            ("scan", scan, OPENING),
            ("rescan", rescan, OPENING),
            ("fingerprint", fingerprint, OPENING),
            ("startup", startup, OPENING),
            ("open", open, OPENING),
            ("keystroke", typing, GESTURE),
            ("save", saved, OPENING),
            ("palette, to the end of the event", shown, GESTURE),
            ("palette, with all its work", palette, GESTURE),
            ("palette letter", letter, GESTURE),
            ("palette word", absent, GESTURE),
            ("note written elsewhere", outside, OPENING),
        ] {
            within(&format!("{notes} notes, {what}"), took, ceiling);
        }
        rows.push(format!(
            "| {notes} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {memory} |",
            ms(scan),
            ms(rescan),
            ms(fingerprint),
            ms(startup),
            ms(open),
            ms(typing),
            ms(saved),
            ms(shown),
            ms(palette),
            ms(letter),
            ms(absent),
            ms(outside)
        ));
        cx.update(|_, cx| {
            cx.windows().iter().for_each(|w| {
                w.update(cx, |_, window, _| window.remove_window()).ok();
            })
        });
        cx.run_until_parked();
    }
    println!(
        "\n| notes | scan (ms) | rescan (ms) | fingerprint (ms) | startup (ms) | open 5000 l. (ms) | keystroke 5000 l. (ms) | save 5000 l. (ms) | palette: open (ms) | palette: with the count of broken links (ms) | palette: one letter (ms) | palette: a letter of a word in no note (ms) | note written elsewhere, main thread (ms) | memory (MB) |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    rows.iter().for_each(|row| println!("{row}"));
}

#[gpui::test]
#[ignore]
fn bench(cx: &mut TestAppContext) {
    crate::views::editor::MEASURING.store(true, std::sync::atomic::Ordering::Relaxed);
    let root = TempDir::new("bench");
    synthetic_vault(&root, 2000);
    let _config = isolated_config(&root);
    config::keep(config::File::Layout, "tree split 260 0");

    let start = Instant::now();
    let scanned = vault::rescan(&root, &[]);
    within("vault scan", start.elapsed(), OPENING);
    let start = Instant::now();
    let again = vault::rescan(&root, &scanned.0);
    within("new scan, nothing changed", start.elapsed(), OPENING);
    assert_eq!(again.0.len(), scanned.0.len());

    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.open_note(&root.join("Grosse.md"), cx));
    cx.run_until_parked();
    let time = |what: &str, cx: &mut gpui::VisualTestContext, act: &dyn Fn(&mut gpui::VisualTestContext)| {
        let start = Instant::now();
        for _ in 0..20 {
            act(cx);
            cx.run_until_parked();
        }
        within(what, start.elapsed() / 20, GESTURE);
    };
    time("keystroke", cx, &|cx| cx.simulate_input("a"));
    time("down arrow", cx, &|cx| cx.simulate_keystrokes("down"));
    time("Enter", cx, &|cx| cx.simulate_keystrokes("enter"));
    time("wheel", cx, &|cx| {
        cx.simulate_event(gpui::ScrollEvent {
            position: point(px(700.), px(300.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-40.))),
            ..Default::default()
        })
    });
    time("word then undo", cx, &|cx| {
        cx.simulate_input("mot ");
        cx.simulate_keystrokes("secondary-z");
    });
    for lines in [300, 1000] {
        let body: String = (0..lines)
            .map(|j| format!("Ligne {j} avec **gras**, `code`, [[Note {}]] et #tag{} -> fin.\n", j % 2000, j % 12))
            .collect();
        shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load(format!("# Note\n\n{body}"), 100, cx)));
        cx.run_until_parked();
        time(&format!("keystroke in a {lines}-line note"), cx, &|cx| cx.simulate_input("a"));
    }
    shell
        .update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load("# Courte\n\nun peu de texte\n".into(), 20, cx)));
    cx.run_until_parked();
    time("keystroke in a short note", cx, &|cx| cx.simulate_input("a"));
    let rows: String = (0..400)
        .map(|j| {
            format!(
                "| Ligne {j} | texte moyen avec **gras** et `code` {j} | {}| [[Note {}]] | x | y |\n",
                "mot ".repeat(j % 30),
                j
            )
        })
        .collect();
    let table = format!("# Tableau\n\n| A | B | C | D | E | F |\n| --- | --- | --- | --- | --- | --- |\n{rows}");
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load(table, 120, cx)));
    cx.run_until_parked();
    time("keystroke in a 400-row table", cx, &|cx| cx.simulate_input("a"));
    time("down arrow in this table", cx, &|cx| cx.simulate_keystrokes("down"));
    time("wheel on this table", cx, &|cx| {
        cx.simulate_event(gpui::ScrollEvent {
            position: point(px(700.), px(300.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-40.))),
            ..Default::default()
        })
    });
}

#[gpui::test]
#[ignore]
fn vim_keys(cx: &mut TestAppContext) {
    crate::views::editor::MEASURING.store(true, std::sync::atomic::Ordering::Relaxed);
    let root = TempDir::new("bench-vim");
    let _config = isolated_config(&root);
    let body: String = (0..5000).map(|j| format!("Ligne {j} avec **gras**, `code`, [[Note {j}]] -> fin.\n")).collect();
    let note = root.join("Grosse.md");
    fs::write(&note, format!("---\nyear: 2020\n---\n# Grosse\n\n{body}")).unwrap();
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| s.open(&note, window, cx));
    cx.run_until_parked();
    let time = |what: &str, cx: &mut gpui::VisualTestContext, keys: &str| {
        let start = Instant::now();
        for _ in 0..50 {
            cx.simulate_input(keys);
            cx.run_until_parked();
        }
        within(what, start.elapsed() / 50 / keys.len() as u32, GESTURE);
    };
    time("a letter, Vim off", cx, "a");
    shell.update_in(cx, |s, window, cx| s.toggle_vim(window, cx));
    cx.run_until_parked();
    for (what, keys) in [("j", "j"), ("w", "w"), ("gj, each key", "gj"), ("x", "x"), ("G and gg, each key", "Ggg")] {
        time(what, cx, keys);
    }
    cx.simulate_input("/avec");
    cx.simulate_keystrokes("enter");
    time("n, the matches lit", cx, "n");
    cx.simulate_input("i");
    time("a letter in insert mode", cx, "a");
}

#[gpui::test]
#[ignore]
fn embed_scale(cx: &mut TestAppContext) {
    crate::views::editor::MEASURING.store(true, std::sync::atomic::Ordering::Relaxed);
    let root = TempDir::new("embed");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    let source: String = (0..40).map(|i| format!("## Section {i}\n\nUn paragraphe assez long pour passer à la ligne dans la page, avec du *style* et du `code`.\n\n- un\n- deux\n\n| a | b |\n| - | - |\n| {i} | x |\n\n")).collect();
    fs::write(root.join("Source.md"), format!("# Source\n\n{source}")).unwrap();
    for n in std::env::var("STACKS_EMBEDS")
        .ok()
        .map_or(vec![1usize, 5, 20, 50], |v| v.split(',').filter_map(|n| n.parse().ok()).collect())
    {
        let body: String = (0..n).map(|i| format!("texte {i}\n\n![[Source#Section {}]]\n\n", i % 40)).collect();
        let file = root.join(format!("Hote{n}.md"));
        fs::write(&file, format!("# Hote\n\n{body}fin\n")).unwrap();
        shell.update(cx, |s, cx| s.rescan(cx));
        cx.run_until_parked();
        let start = Instant::now();
        shell.update_in(cx, |s, window, cx| {
            s.open_note(&file, cx);
            window.focus(&s.pane().editor.focus_handle(cx), cx);
        });
        cx.run_until_parked();
        let opened = start.elapsed();
        let at = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().len() - 2);
        shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.place_cursor(at, cx)));
        cx.run_until_parked();
        let start = Instant::now();
        for _ in 0..20 {
            cx.simulate_input("a");
            cx.run_until_parked();
        }
        let shown = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).embeds_shown());
        let found = shown.iter().filter(|(_, why, _)| why.is_none()).count();
        println!("{n:3} embeds ({found} shown)");
        within("   opening", opened, OPENING);
        within("   a keystroke", start.elapsed() / 20, GESTURE);
    }
}

#[gpui::test]
#[ignore]
fn hundred_tabs(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "hundred-tabs");
    let body: String =
        (0..400).map(|n| format!("Ligne {n} d'une note assez longue, avec du **gras** et un [[lien]].\n")).collect();
    for n in 0..100 {
        fs::write(root.join(format!("Note {n:03}.md")), format!("# Note {n}\n\n{body}")).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    let rss = || {
        fs::read_to_string("/proc/self/statm")
            .ok()
            .and_then(|s| s.split(' ').nth(1)?.parse::<usize>().ok())
            .unwrap_or(0)
            * 4
            / 1024
    };
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join("Note 000.md"), window, cx));
    cx.run_until_parked();
    let start = Instant::now();
    for _ in 0..50 {
        cx.simulate_input("a");
        cx.run_until_parked();
    }
    within("keystroke with 1 tab", start.elapsed() / 50, GESTURE);
    let before = rss();
    let start = Instant::now();
    for n in 1..100 {
        let path = root.join(format!("Note {n:03}.md"));
        shell.update_in(cx, |s, window, cx| s.open(&path, window, cx));
        cx.run_until_parked();
    }
    println!("memory +{} MB", rss() - before);
    within("open 100 tabs, each drawn", start.elapsed(), OPENING);
    let start = Instant::now();
    for _ in 0..100 {
        cx.simulate_keystrokes("ctrl-tab");
        cx.run_until_parked();
    }
    within("switch, per tab", start.elapsed() / 100, GESTURE);
    let start = Instant::now();
    for _ in 0..50 {
        cx.simulate_input("a");
        cx.run_until_parked();
    }
    println!("memory now +{} MB", rss() - before);
    within("keystroke with 100 tabs", start.elapsed() / 50, GESTURE);
}

#[gpui::test]
#[ignore]
fn motion_cost(cx: &mut TestAppContext) {
    crate::views::editor::MEASURING.store(true, std::sync::atomic::Ordering::Relaxed);
    let root = TempDir::new("motion");
    synthetic_vault(&root, 5000);
    let _config = isolated_config(&root);
    config::keep(config::File::Layout, "tree split 260 0");
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.open_note(&root.join("Grosse.md"), cx));
    cx.run_until_parked();
    for motion in ["off", "on", "off", "on"] {
        shell.update_in(cx, |s, window, cx| {
            s.prefs.motion = motion.into();
            s.restyle(window, cx);
        });
        cx.run_until_parked();
        let start = Instant::now();
        for _ in 0..50 {
            cx.simulate_input("a");
            cx.run_until_parked();
        }
        within(&format!("motion {motion}: keystroke"), start.elapsed() / 50, GESTURE);
        let mut worst = std::time::Duration::ZERO;
        for _ in 0..50 {
            shell.update_in(cx, |s, window, cx| s.show_nav(Mode::Tree, true, window, cx));
            let start = Instant::now();
            cx.simulate_input("a");
            worst = worst.max(start.elapsed());
            cx.run_until_parked();
        }
        within(&format!("motion {motion}: keystroke during the panel's fade, worst"), worst, GESTURE);
        shell.update_in(cx, |s, window, cx| s.show_nav(Mode::Tree, false, window, cx));
        cx.run_until_parked();
        let start = Instant::now();
        for _ in 0..100 {
            shell.update_in(cx, |s, window, cx| {
                s.nav_fold(true, window, cx);
                s.nav_fold(false, window, cx);
            });
            cx.run_until_parked();
        }
        within(&format!("motion {motion}: unfold then fold"), start.elapsed() / 100, GESTURE);
    }
}

#[gpui::test]
#[ignore]
fn board_frame(cx: &mut TestAppContext) {
    let root = TempDir::new("board-frame");
    let _config = isolated_config(&root);
    let note = root.join("Mille.md");
    let cards: String = (0..1000).map(|i| format!("- [{}] Carte {i}\n", if i % 3 == 0 { 'x' } else { ' ' })).collect();
    fs::write(&note, format!("---\nkanban: true\n---\n# Mille\n\n## Tout\n\n{cards}\n## Rien\n")).unwrap();
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx.run_until_parked();
    let start = Instant::now();
    shell.update(cx, |s, cx| s.open_note(&note, cx));
    cx.run_until_parked();
    within("opening + first frame", start.elapsed(), OPENING);
    let mut frames = Vec::new();
    for _ in 0..20 {
        let begin = Instant::now();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        frames.push(begin.elapsed());
    }
    frames.sort();
    spread("frame", &frames);
}

#[gpui::test]
#[ignore]
fn comments_frame(cx: &mut TestAppContext) {
    let root = TempDir::new("comments-frame");
    let _config = isolated_config(&root);
    let note = root.join("Cent.md");
    let lines: String =
        (0..100).map(|i| format!("Ligne {i} avec {{==un passage==}}{{>>commentaire {i}<<}} au milieu.\n")).collect();
    fs::write(&note, format!("# Cent\n\n{lines}")).unwrap();
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.open_note(&note, cx));
    cx.run_until_parked();
    let mut frames = Vec::new();
    for i in 0..20 {
        shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.place_cursor(20 + i * 70, cx)));
        let begin = Instant::now();
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        frames.push(begin.elapsed());
    }
    frames.sort();
    spread("100 comments, frame after a caret move", &frames);
}

#[gpui::test]
#[ignore]
fn graph_frame(cx: &mut TestAppContext) {
    let root = TempDir::new("graph-frame");
    let notes = 5000;
    for i in 0..notes {
        let dir = root.join(format!("d{}", i % 40));
        fs::create_dir_all(&dir).unwrap();
        let body: String = [1, 7, 1237].iter().map(|k| format!("Vers [[Note {}]]\n", (i * k + k) % notes)).collect();
        fs::write(dir.join(format!("Note {i}.md")), format!("# Note {i}\n\n{body}")).unwrap();
    }
    let _config = isolated_config(&root);
    config::keep(config::File::Layout, "graph split 260 0");
    cx.update(bind_keys);
    cx.update(init_fonts);
    let start = Instant::now();
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx.run_until_parked();
    within("startup + arrangement + first frame", start.elapsed(), OPENING);
    println!("graph (nodes, edges): {:?}", shell.read_with(cx, |s, cx| s.graph.read(cx).size()));
    let mut frames = Vec::new();
    for i in 0..21 {
        let begin = Instant::now();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if i == 0 {
            within("first forced frame", begin.elapsed(), OPENING);
        } else {
            frames.push(begin.elapsed());
        }
    }
    frames.sort();
    spread("graph frame", &frames);
}

#[gpui::test]
#[ignore]
fn help_scroll(cx: &mut TestAppContext) {
    let root = TempDir::new("help-scroll");
    fs::write(root.join("Note.md"), "# Note\n\ntexte\n").unwrap();
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| s.set_help(true, window, cx));
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    let time = |what: &str, cx: &mut gpui::VisualTestContext, act: &dyn Fn(&mut gpui::VisualTestContext)| {
        let mut all = Vec::new();
        for _ in 0..41 {
            let begin = Instant::now();
            act(cx);
            cx.run_until_parked();
            all.push(begin.elapsed());
        }
        all.sort();
        spread(what, &all);
    };
    time("frame without help", cx, &|cx| {
        shell.update_in(cx, |s, window, cx| s.set_help(false, window, cx));
        cx.update(|window, _| window.refresh());
    });
    shell.update_in(cx, |s, window, cx| s.set_help(true, window, cx));
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    time("help_rows only", cx, &|cx| {
        shell.update(cx, |s, cx| {
            let _ = s.help_rows(cx);
        })
    });
    println!("rows: {}", shell.update(cx, |s, cx| s.help_rows(cx).iter().map(|(_, r)| r.len()).sum::<usize>()));
    time("render_help build only", cx, &|cx| {
        shell.update(cx, |s, cx| {
            let _ = s.render_help(false, cx);
        })
    });
    time("help frame", cx, &|cx| cx.update(|window, _| window.refresh()));
    println!("list bounds: {:?}", shell.read_with(cx, |s, _| s.help.scroll.bounds()));
    cx.simulate_mouse_move(point(px(960.), px(500.)), None, gpui::Modifiers::none());
    time("help wheel step", cx, &|cx| {
        cx.simulate_event(gpui::ScrollEvent {
            position: point(px(960.), px(500.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-10.))),
            ..Default::default()
        })
    });
    println!("scrolled: {:?}", shell.read_with(cx, |s, _| s.help.scroll.offset()));
}

#[gpui::test]
#[ignore]
fn listing_frame(cx: &mut TestAppContext) {
    let root = TempDir::new("listing-frame");
    let dir = root.join("Mille");
    fs::create_dir_all(&dir).unwrap();
    for i in 0..1000 {
        fs::write(
            dir.join(format!("Note {i}.md")),
            format!("---\nstatus: ouvert\nrating: {}\n---\n# Note {i}\n", i % 5),
        )
        .unwrap();
    }
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx.run_until_parked();
    let start = Instant::now();
    shell.update_in(cx, |s, window, cx| s.open_listing(dir.clone(), window, cx));
    cx.run_until_parked();
    within("opening + first frame", start.elapsed(), OPENING);
    let mut frames = Vec::new();
    for _ in 0..20 {
        let begin = Instant::now();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        frames.push(begin.elapsed());
    }
    frames.sort();
    spread("frame", &frames);
    let begin = Instant::now();
    for _ in 0..20 {
        shell.update(cx, |s, cx| assert_eq!(s.listed(cx).unwrap().1.len(), 1000));
    }
    within("rows only (listed)", begin.elapsed() / 20, GESTURE);
}

#[gpui::test]
#[ignore]
fn base_scroll(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "base-bench");
    fs::create_dir(root.join("Refs")).unwrap();
    for n in 0..3000 {
        let front = format!(
            "title: Étude numéro {n}\nauthors: [\"[[Author {}]]\", Other]\nyear: {}\nstatus: queued\nread: false\ncitekey: key{n}\nadded: 2026-01-11",
            n % 90,
            1900 + n % 126
        );
        fs::write(root.join(format!("Refs/{n}.md")), format!("---\n{front}\n---\n# {n}\n")).unwrap();
    }
    let file = root.join("Refs.base");
    fs::write(&file, "filters: file.inFolder(\"Refs\")\nviews: [{order: [file.name, title, authors, year, status, read, citekey, added]}]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    let start = Instant::now();
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&file, window, cx));
    settle(cx);
    within("opening", start.elapsed(), OPENING);
    let mut frames: Vec<Duration> = (0..200)
        .map(|_| {
            let start = Instant::now();
            cx.simulate_keystrokes("pagedown");
            cx.update(|window, cx| window.draw(cx).clear(cx));
            start.elapsed()
        })
        .collect();
    frames.sort();
    let middle = frames[frames.len() / 2];
    println!("base: a page further and its frame, median {middle:?}, worst {:?}", frames.last().unwrap());
    assert!(middle < Duration::from_millis(8), "{middle:?}");
}

#[gpui::test]
#[ignore]
fn base_of_a_big_vault(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "base-big");
    for n in 0..21_000 {
        let dir = root.join(format!("d{}", n % 40));
        fs::create_dir_all(&dir).unwrap();
        let front = format!("title: Étude {n}\nyear: {}\nstatus: queued\ntags: [a, b{}]", 1900 + n % 126, n % 7);
        fs::write(dir.join(format!("Note {n}.md")), format!("---\n{front}\n---\n# {n}\n[[Note {}]]\n", n / 2)).unwrap();
    }
    let file = root.join("All.base");
    fs::write(&file, "views: [{order: [file.name, title, year, status, file.tags, file.folder]}]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    let mut timed = |what: &str, act: &mut dyn FnMut(&mut gpui::VisualTestContext)| {
        let start = Instant::now();
        act(cx);
        let handled = start.elapsed();
        settle(cx);
        println!("{what}: {handled:?} to the end of the event, {:?} with all its work", start.elapsed());
        assert!(start.elapsed() < GESTURE, "{what}");
    };
    timed("opening", &mut |cx| shell.update_in(cx, |s, window, cx| s.open_from_nav(&file, window, cx)));
    timed("sorting", &mut |cx| cx.simulate_keystrokes("right alt-down"));
    for letter in ["1", "9", "9"] {
        timed("a letter in the filter", &mut |cx| cx.simulate_input(letter));
    }
    timed("back to every row", &mut |cx| cx.simulate_keystrokes("escape"));
    timed("everything selected", &mut |cx| cx.simulate_keystrokes("secondary-a"));
    timed("a page with everything selected", &mut |cx| cx.simulate_keystrokes("pagedown"));
    timed("everything let go", &mut |cx| cx.simulate_keystrokes("escape"));
    timed("a cell typed in", &mut |cx| cx.simulate_keystrokes("f2"));
    timed("a letter in the cell", &mut |cx| cx.simulate_input("x"));
    timed("a cell rewritten", &mut |cx| cx.simulate_keystrokes("enter"));
}
