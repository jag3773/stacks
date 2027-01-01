use super::*;
use platform::config;

#[gpui::test]
fn commands_are_found(cx: &mut TestAppContext) {
    let root = TempDir::new("commands");
    fs::write(root.join("data.csv"), "name;age\nAna;31\nBob;27\n").unwrap();
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    let text =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
    cx.simulate_input("dog");
    let runs = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.palette.as_ref().map(|p| p.read(cx).runs()).unwrap_or_default())
    };
    let mode =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.palette.as_ref().map(|p| p.read(cx).mode()));

    cx.simulate_keystrokes("f10");
    assert_eq!(mode(cx), Some((true, "Note")));
    let all = runs(cx);
    assert!(all.contains(&"app::NewNote") && all.contains(&"editor::Bold"), "{all:?}");
    assert!(!all.contains(&"sheet::Copy") && !all.contains(&"canvas::Erase"));
    cx.simulate_keystrokes("escape");
    assert_eq!(mode(cx), None);
    assert!(shell.update_in(cx, |s, window, cx| s.pane().editor.focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("secondary-a f10");
    cx.simulate_input("bold");
    assert_eq!(runs(cx), ["editor::Bold"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(mode(cx), None);
    assert_eq!(text(cx), "**dog**");
    let at = cx.debug_bounds("nav-commands").expect("the rail button").center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(mode(cx).map(|m| m.0), Some(true));
    cx.simulate_input("shortcuts");
    let at = cx.debug_bounds("command-app::ToggleHelp").expect("the command is shown").center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert!(shell.read_with(cx, |s, _| s.palette.is_none() && s.help.open));
    shell.update_in(cx, |s, window, cx| s.set_help(false, window, cx));

    cx.simulate_keystrokes("secondary-z secondary-a secondary-p");
    cx.simulate_input("italic");
    assert_eq!(runs(cx), ["editor::Italic"]);
    cx.simulate_keystrokes("home");
    cx.simulate_input(">");
    assert_eq!(mode(cx), Some((true, "Note")));
    assert_eq!(shell.read_with(cx, |s, cx| s.palette.as_ref().unwrap().read(cx).listed()), 1);
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "*dog*");

    shell.update(cx, |s, cx| {
        let (notes, dirs, images) = vault::rescan(&root, &[]);
        s.sync(notes, dirs, images, cx);
    });
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("data.csv");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(
        shell.update_in(cx, |s, window, cx| s
            .shown_sheet()
            .is_some_and(|sheet| sheet.focus_handle(cx).is_focused(window)))
    );
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap());
    cx.simulate_keystrokes("f10");
    assert_eq!(mode(cx), Some((true, "CSV table")));
    let first = runs(cx)[0];
    assert!(first.starts_with("editor::Table") || first.starts_with("sheet::"), "{first}");
    cx.simulate_keystrokes("escape f1");
    assert_eq!(shell.read_with(cx, |s, cx| s.help_rows(cx)[0].0), "CSV tables");
    cx.simulate_keystrokes("f1");
    cx.run_until_parked();
    let on_sheet = |cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| {
            s.shown_sheet().is_some_and(|sheet| sheet.focus_handle(cx).is_focused(window))
        })
    };
    assert!(on_sheet(cx));
    cx.simulate_keystrokes("secondary-p");
    assert!(runs(cx).contains(&"editor::TableRowAbove"), "{:?}", runs(cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(on_sheet(cx));
    sheet.update(cx, |sheet, cx| sheet.pick("col", 0, cx));
    cx.run_until_parked();
    cx.simulate_mouse_move(gpui::point(px(400.), px(300.)), None, gpui::Modifiers::none());
    let at = cx.debug_bounds("sheet-span-editor::TableColRight").expect("the gesture is in the bar").center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(sheet.read_with(cx, |sheet, _| sheet.table().cols()), 3);
    sheet.update(cx, |sheet, cx| sheet.pick("row", 1, cx));
    cx.run_until_parked();
    cx.simulate_mouse_move(gpui::point(px(400.), px(300.)), None, gpui::Modifiers::none());
    let at = cx.debug_bounds("sheet-span-sheet::DeleteRows").expect("a whole row has its gestures").center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(
        sheet.read_with(cx, |sheet, _| (sheet.table().rows(), sheet.table().cell(1, 0).to_string())),
        (2, "Bob".to_string())
    );
}

#[gpui::test]
fn block_handles(cx: &mut TestAppContext) {
    let root = TempDir::new("blocks");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    let note = "# Title\n\nOne\n\nTwo\n\n- a\n    - nest\n- b\n";
    let text =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    let load = |cx: &mut gpui::VisualTestContext, text: &str| {
        shell.update_in(cx, |s, window, cx| {
            s.pane().editor.update(cx, |e, cx| e.load(text.to_string(), 0, cx));
            window.focus(&s.pane().editor.focus_handle(cx), cx);
        });
        cx.run_until_parked();
    };
    load(cx, note);
    let none = gpui::Modifiers::none();
    let spot = |cx: &mut gpui::VisualTestContext, needle: &str| {
        let at = text(cx).find(needle).unwrap();
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(at).unwrap()) + gpui::point(px(3.), px(0.))
    };
    let hover = |cx: &mut gpui::VisualTestContext, needle: &str| {
        let at = spot(cx, needle);
        cx.simulate_mouse_move(at, None, none);
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).hovered_block().map(str::to_string))
    };
    let handle = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).block_handle()).expect("the handle is there")
    };

    assert_eq!(hover(cx, "Title"), None);
    assert_eq!(hover(cx, "One").as_deref(), Some("One"));
    assert_eq!(hover(cx, "- a").as_deref(), Some("- a\n    - nest"));
    assert_eq!(hover(cx, "nest").as_deref(), Some("    - nest"));
    let inner = handle(cx).0;
    hover(cx, "- b");
    assert!(inner.left() > handle(cx).0.left() + px(10.), "{inner:?}");
    hover(cx, "One");
    let (grip, plus) = handle(cx);
    assert!(plus.is_some_and(|plus| plus.right() <= grip.left()));
    let to = spot(cx, "- a") - gpui::point(px(0.), px(8.));
    cx.simulate_mouse_down(grip.center(), MouseButton::Left, none);
    cx.simulate_mouse_move(grip.center() + gpui::point(px(0.), px(10.)), MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(text(cx), "# Title\n\nTwo\n\nOne\n\n- a\n    - nest\n- b\n");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note);
    hover(cx, "- b");
    let (grip, _) = handle(cx);
    let to = spot(cx, "- a") - gpui::point(px(0.), px(8.));
    cx.simulate_mouse_down(grip.center(), MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(text(cx), "# Title\n\nOne\n\nTwo\n\n- b\n- a\n    - nest\n");
    cx.simulate_keystrokes("secondary-z");

    hover(cx, "Two");
    let (grip, _) = handle(cx);
    cx.simulate_click(grip.center(), none);
    assert!(shell.read_with(cx, |s, _| s.menu.as_ref().is_some_and(|m| m.block())));
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).selected().to_string()), "Two");
    shell.update_in(cx, |s, window, cx| {
        s.menu_do(nav::Do::Block(editor::BlockOp::Turn(block::Turn::Heading(2))), None, window, cx)
    });
    assert_eq!(text(cx), "# Title\n\nOne\n\n## Two\n\n- a\n    - nest\n- b\n");
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Block(editor::BlockOp::Duplicate), None, window, cx));
    assert_eq!(text(cx), "# Title\n\nOne\n\n## Two\n\n## Two\n\n- a\n    - nest\n- b\n");
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Block(editor::BlockOp::Delete), None, window, cx));
    cx.simulate_keystrokes("secondary-z secondary-z secondary-z");
    assert_eq!(text(cx), note);

    load(cx, note);
    let place = |cx: &mut gpui::VisualTestContext, needle: &str| {
        let at = note.find(needle).unwrap();
        shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.place_cursor(at, cx)));
    };
    place(cx, "One");
    cx.simulate_keystrokes("alt-down");
    assert_eq!(text(cx), "# Title\n\nTwo\n\nOne\n\n- a\n    - nest\n- b\n");
    cx.simulate_keystrokes("alt-up");
    assert_eq!(text(cx), note);
    cx.simulate_keystrokes("alt-up");
    assert_eq!(text(cx), note, "nothing goes above the title");
    place(cx, "- a");
    cx.simulate_keystrokes("alt-down");
    assert_eq!(text(cx), "# Title\n\nOne\n\nTwo\n\n- b\n- a\n    - nest\n");

    load(cx, note);
    hover(cx, "One");
    let (_, plus) = handle(cx);
    cx.simulate_click(plus.unwrap().center(), none);
    assert_eq!(text(cx), "# Title\n\nOne\n\n/\n\nTwo\n\n- a\n    - nest\n- b\n");
    cx.simulate_input("h1");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).starts_with("# Title\n\nOne\n\n# "), "{}", text(cx));
}

#[gpui::test]
fn templates_journey(cx: &mut TestAppContext) {
    let root = TempDir::new("tpl");
    fs::write(root.join("Groceries.md"), "# Groceries\n\n- milk #home\n").unwrap();
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.run_until_parked();
    let text =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    let told = |cx: &mut gpui::VisualTestContext, tone, part: &str| shell.read_with(cx, |s, _| s.told(tone, part));
    let palette = |cx: &mut gpui::VisualTestContext, typed: &str| {
        cx.simulate_keystrokes("secondary-p");
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
    };
    let start = |cx: &mut gpui::VisualTestContext, act: TemplateAct| {
        shell.update_in(cx, |s, window, cx| {
            if act == TemplateAct::Save { s.save_as_template(window, cx) } else { s.open_templates(act, window, cx) }
        });
    };
    let rescan = |cx: &mut gpui::VisualTestContext| {
        shell.update(cx, |s, cx| {
            let (notes, dirs, images) = vault::rescan(&root, &[]);
            s.sync(notes, dirs, images, cx);
        });
        cx.run_until_parked();
    };
    palette(cx, "new note from");
    assert!(told(cx, Tone::Info, "No template"));
    assert!(!root.join("Templates").exists());
    fs::create_dir_all(root.join("Modèles/Nested")).unwrap();
    fs::write(
        root.join("Modèles/Meeting.md"),
        "# {{title}}\n\nOn {{date}} at {{time}} #model [[{{title}}]]\n\n## Notes\n\n{{cursor}}\n",
    )
    .unwrap();
    fs::write(root.join("Modèles/Nested/Idea.md"), "idea {{unknown}}").unwrap();
    rescan(cx);
    let kept = shell.read_with(cx, |s, _| {
        s.notes
            .iter()
            .filter(|n| n.name == "Meeting" || n.name == "Idea")
            .map(|n| (n.tags.len(), n.links.len()))
            .collect::<Vec<_>>()
    });
    assert_eq!(kept, [(0, 0), (0, 0)]);
    assert!(
        shell.read_with(cx, |s, _| s.wiki_path("Meeting").is_none() && s.wiki_path("model").is_none()),
        "a link does not target a template"
    );
    palette(cx, "new note from");
    cx.simulate_input("Mee");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Monday 3");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let made = shell.read_with(cx, |s, _| s.pane().path.clone().unwrap());
    assert_eq!(made.file_name().unwrap(), "Monday 3.md");
    let day = date_name(today());
    let body = fs::read_to_string(&made).unwrap();
    let stamp = body.split(&format!("On {day} at ")).nth(1).map(|rest| rest[..5].to_string()).unwrap_or_default();
    assert!(
        stamp.len() == 5 && stamp.as_bytes()[2] == b':' && stamp.bytes().filter(u8::is_ascii_digit).count() == 4,
        "time: {stamp:?} in {body}"
    );
    assert!(body.starts_with("# Monday 3\n\nOn ") && body.contains("[[Monday 3]]") && !body.contains("{{"), "{body}");
    assert_eq!(text(cx), body);
    assert_eq!(
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position()),
        body.len() - 1,
        "the cursor is at the {{cursor}} mark"
    );
    cx.simulate_input("!");
    assert!(text(cx).ends_with("## Notes\n\n!\n"), "{}", text(cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), body);
    fs::write(&made, "# Monday 3\n\nwritten by hand\n").unwrap();
    start(cx, TemplateAct::New);
    cx.simulate_input("Mee");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Monday 3");
    cx.simulate_keystrokes("enter");
    assert!(told(cx, Tone::Failed, "already has the name"));
    assert_eq!(fs::read_to_string(&made).unwrap(), "# Monday 3\n\nwritten by hand\n");
    let files = |root: &Path| fs::read_dir(root).unwrap().count();
    let before = files(&root);
    start(cx, TemplateAct::New);
    cx.simulate_input("Idea");
    cx.simulate_keystrokes("enter enter");
    assert_eq!(files(&root), before, "an empty name creates nothing");
    start(cx, TemplateAct::New);
    cx.simulate_input("Idea");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("a/b:c");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(root.join("abc.md")).unwrap(), "idea {{unknown}}");
    fs::write(root.join("Modèles/Broken.md"), [0xff, 0xfe, 0x00]).unwrap();
    fs::write(root.join("Modèles/Empty.md"), "").unwrap();
    rescan(cx);
    start(cx, TemplateAct::New);
    cx.simulate_input("Broken");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Nothing");
    cx.simulate_keystrokes("enter");
    assert!(told(cx, Tone::Failed, "Template not read") && !root.join("Nothing.md").exists());
    start(cx, TemplateAct::New);
    cx.simulate_input("Empty");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Blank");
    cx.simulate_keystrokes("enter");
    assert_eq!(fs::read(root.join("Blank.md")).unwrap(), b"");
    shell.update(cx, |s, cx| s.open_note(&made, cx));
    let before = text(cx);
    shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
    cx.simulate_keystrokes("secondary-end");
    start(cx, TemplateAct::Insert);
    cx.simulate_input("Mee");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).starts_with(&format!("{before}# Monday 3\n\nOn ")), "{}", text(cx));
    assert_eq!(text(cx).matches("[[Monday 3]]").count(), before.matches("[[Monday 3]]").count() + 1);
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), before);
    start(cx, TemplateAct::Save);
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Copy");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(root.join("Modèles/Copy.md")).unwrap(), markdown::templatize(&before));
    assert!(fs::read_to_string(root.join("Modèles/Copy.md")).unwrap().starts_with("# {{title}}\n"));
    assert!(!root.join("Templates").exists());
    let name = date_name(today());
    if let Some(old) = shell.read_with(cx, |s, _| s.wiki_path(&name)) {
        fs::remove_file(old).unwrap();
    }
    rescan(cx);
    fs::write(root.join("Modèles/Daily.md"), "# {{title}}\n\n- [ ] {{cursor}}").unwrap();
    rescan(cx);
    cx.simulate_keystrokes("secondary-j");
    cx.run_until_parked();
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().path.clone().unwrap().file_name().unwrap().to_string_lossy().into_owned()),
        format!("{name}.md")
    );
    assert_eq!(text(cx), format!("# {name}\n\n- [ ] "));
    cx.simulate_keystrokes("secondary-j");
    assert_eq!(text(cx), format!("# {name}\n\n- [ ] "));
}

#[gpui::test]
fn formatting_journey(cx: &mut TestAppContext) {
    let root = TempDir::new("fmt");
    fs::write(root.join("Note.md"), "x").unwrap();
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    cx.simulate_resize(size(px(900.), px(600.)));
    cx.run_until_parked();
    let text =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    let pick = |cx: &mut gpui::VisualTestContext, note: &str, from: usize, len: usize| {
        let at = note.char_indices().nth(from).map_or(note.len(), |(i, _)| i);
        shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load(note.to_string(), at, cx)));
        cx.run_until_parked();
        if len > 0 {
            cx.simulate_keystrokes(&"shift-right ".repeat(len));
        }
    };
    let selected =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).selected_text());
    let styles =
        |cx: &mut gpui::VisualTestContext| shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, _| e.styles()));
    for (key, shown, flag) in [
        ("secondary-b", "my **dog** ran", markdown::BOLD),
        ("secondary-i", "my *dog* ran", markdown::ITALIC),
        ("secondary-u", "my <u>dog</u> ran", markdown::UNDER),
        ("secondary-shift-x", "my ~~dog~~ ran", markdown::STRIKE),
        ("secondary-shift-h", "my ==dog== ran", markdown::HIGHLIGHT),
        ("secondary-shift-k", "my `dog` ran", markdown::CODE),
    ] {
        pick(cx, "my dog ran", 3, 3);
        assert_eq!(styles(cx), 0, "{key}");
        cx.simulate_keystrokes(key);
        assert_eq!((text(cx), selected(cx).as_str()), (shown.to_string(), "dog"), "{key}");
        assert_eq!(styles(cx), flag, "{key}: the button lights up");
        cx.simulate_keystrokes(key);
        assert_eq!((text(cx), selected(cx).as_str()), ("my dog ran".to_string(), "dog"), "{key} removed");
        cx.simulate_keystrokes(key);
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(text(cx), "my dog ran", "{key} undone");
        cx.simulate_keystrokes("secondary-shift-z");
        assert_eq!(text(cx), shown, "{key} redone");
    }
    pick(cx, "my dog ran", 3, 3);
    cx.simulate_keystrokes("secondary-b secondary-u secondary-shift-h");
    assert_eq!(text(cx), "my **<u>==dog==</u>** ran");
    assert_eq!(styles(cx), markdown::BOLD | markdown::UNDER | markdown::HIGHLIGHT);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "my <u>==dog==</u> ran");
    cx.simulate_keystrokes("secondary-u");
    assert_eq!((text(cx), selected(cx).as_str()), ("my ==dog== ran".to_string(), "dog"));
    pick(cx, "**a *b* c**", 5, 0);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "a *b* c");
    pick(cx, "ab", 1, 0);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "a****b");
    cx.simulate_input("x");
    assert_eq!(text(cx), "a**x**b");
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "axb");
    pick(cx, "ab", 1, 0);
    cx.simulate_keystrokes("secondary-b secondary-b");
    assert_eq!(text(cx), "ab");
    pick(cx, "my dog ran", 3, 4);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "my **dog** ran");
    pick(cx, "- lists", 0, 7);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "- **lists**");
    pick(cx, "# Title", 2, 5);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "# **Title**");
    pick(cx, "a   b", 1, 3);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "a   b");
    for note in ["日本語 é🙂", "é", "🙂", "a|b\\c \"d\""] {
        pick(cx, note, 0, note.chars().count());
        cx.simulate_keystrokes("secondary-b secondary-shift-h");
        assert_eq!(text(cx), format!("**=={note}==**"), "{note}");
        cx.simulate_keystrokes("secondary-shift-h secondary-b");
        assert_eq!(text(cx), note, "{note}");
    }
    let note = "- one\n- two\n\n```\ncode\n```\nend";
    pick(cx, note, 0, note.chars().count());
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "- **one**\n- **two**\n\n```\ncode\n```\n**end**");
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), note);
    cx.simulate_keystrokes("secondary-b secondary-z");
    assert_eq!(text(cx), note);
    pick(cx, "```\nafter", 4, 5);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "```\n**after**");
    pick(cx, "```\ncode\n```", 5, 4);
    cx.simulate_keystrokes("secondary-b secondary-u");
    assert_eq!(text(cx), "```\ncode\n```");
    pick(cx, "```\ncode\n```", 6, 0);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(text(cx), "```\ncode\n```");
    pick(cx, "| a | b |\n| --- | --- |\n| c | d |", 26, 1);
    cx.simulate_keystrokes("secondary-b");
    assert!(text(cx).contains("| **c** |"), "{}", text(cx));
    pick(cx, "my cat\nmy horse", 0, 0);
    cx.simulate_keystrokes("secondary-d secondary-d secondary-u");
    assert_eq!(text(cx), "<u>my</u> cat\n<u>my</u> horse");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), "my cat\nmy horse");
    cx.simulate_keystrokes("escape");

    pick(cx, "my dog ran", 3, 3);
    let (bar, counts, pane) = (
        cx.debug_bounds("format-bar").unwrap(),
        cx.debug_bounds("counts").unwrap(),
        cx.debug_bounds("pane-0").unwrap(),
    );
    assert!(
        bar.bottom() <= counts.top() && bar.left() >= pane.left() && bar.bottom() <= pane.bottom(),
        "{bar:?} {counts:?} {pane:?}"
    );
    assert!((bar.center().x - pane.center().x).abs() <= px(1.), "{bar:?} {pane:?}");
    assert_eq!((bar.size.height, bar.size.width), (px(30.), px(335.)));
    const NAMES: [&str; 11] = [
        "format-0",
        "format-1",
        "format-2",
        "format-3",
        "format-4",
        "format-5",
        "format-6",
        "format-7",
        "format-8",
        "format-9",
        "format-10",
    ];
    let buttons = |cx: &mut gpui::VisualTestContext| {
        NAMES.iter().map(|name| cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"))).collect::<Vec<_>>()
    };
    let all = buttons(cx);
    assert!(
        all.iter().all(|b| b.size == all[0].size && b.top() == all[0].top() && bar.contains(&b.center())),
        "{all:?}"
    );
    assert!(all.windows(2).all(|w| w[0].right() <= w[1].left()), "{all:?}");
    let mut zooms = vec!["secondary--"; 5];
    zooms.extend(["secondary-="; 21]);
    for key in zooms {
        cx.simulate_keystrokes(key);
        pick(cx, "my dog ran", 3, 3);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let zoom = shell.read_with(cx, |s, _| s.theme.size);
        if shell.read_with(cx, |s, cx| s.pane().editor.read(cx).bar_folded()) {
            assert!(zoom > 16. && cx.debug_bounds("format-toggle").is_some(), "zoom {zoom}: the bar has room");
            continue;
        }
        let all = buttons(cx);
        assert!(all.iter().all(|b| b.top() == all[0].top()), "zoom {zoom}: the bar wraps {all:?}");
    }
    cx.simulate_keystrokes(
        "secondary-0 secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-=",
    );
    let folded = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).bar_folded());
    for (width, fold) in [(540., true), (1400., false), (540., true)] {
        cx.simulate_resize(size(px(width), px(600.)));
        cx.run_until_parked();
        assert_eq!(folded(cx), fold, "{width} px at zoom 23");
    }
    cx.simulate_resize(size(px(900.), px(600.)));
    cx.simulate_keystrokes("secondary-0");
    pick(cx, "my dog ran", 3, 3);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let click = |cx: &mut gpui::VisualTestContext, i: usize| {
        let at = cx.debug_bounds(NAMES[i]).unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::none());
    };
    click(cx, 0);
    assert_eq!((text(cx), selected(cx).as_str()), ("my **dog** ran".to_string(), "dog"));
    assert_eq!(styles(cx), markdown::BOLD);
    click(cx, 2);
    click(cx, 4);
    assert_eq!((text(cx), selected(cx).as_str()), ("my **<u>==dog==</u>** ran".to_string(), "dog"));
    click(cx, 0);
    click(cx, 2);
    click(cx, 4);
    assert_eq!(text(cx), "my dog ran");
    click(cx, 3);
    click(cx, 5);
    assert_eq!(text(cx), "my ~~`dog`~~ ran");
    pick(cx, "my dog ran", 3, 3);
    let open_swatches = |cx: &mut gpui::VisualTestContext| {
        let at = cx.debug_bounds("format-colors").unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    let swatch = |cx: &mut gpui::VisualTestContext, i: usize| {
        const SWATCHES: [&str; 5] = ["swatch-0", "swatch-1", "swatch-2", "swatch-3", "swatch-4"];
        let at = cx.debug_bounds(SWATCHES[i]).unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::none());
    };
    open_swatches(cx);
    let (bar, pops) = (cx.debug_bounds("format-bar").unwrap(), cx.debug_bounds("format-swatches").unwrap());
    assert!(
        pops.bottom() <= bar.top() && pops.left() >= bar.left() && pops.right() <= bar.right() + px(120.),
        "{pops:?} {bar:?}"
    );
    swatch(cx, 1);
    assert_eq!((text(cx), selected(cx).as_str()), ("my <mark class=\"green\">dog</mark> ran".to_string(), "dog"));
    assert_eq!(styles(cx), markdown::HIGHLIGHT);
    open_swatches(cx);
    swatch(cx, 3);
    assert_eq!(text(cx), "my <mark class=\"pink\">dog</mark> ran");
    open_swatches(cx);
    swatch(cx, 3);
    assert_eq!((text(cx), selected(cx).as_str()), ("my dog ran".to_string(), "dog"));
    open_swatches(cx);
    swatch(cx, 0);
    assert_eq!(text(cx), "my ==dog== ran");
    open_swatches(cx);
    swatch(cx, 4);
    click(cx, 4);
    assert_eq!(text(cx), "my dog ran");
    pick(cx, "- a\n- b", 0, 7);
    open_swatches(cx);
    swatch(cx, 2);
    assert_eq!(text(cx), "- <mark class=\"blue\">a</mark>\n- <mark class=\"blue\">b</mark>");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), "- a\n- b");
    open_swatches(cx);
    cx.simulate_keystrokes("escape");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| !s.pane().editor.read(cx).swatches_open()));
    assert_eq!(text(cx), "- a\n- b");
    pick(cx, "my dog ran", 3, 3);
    click(cx, 6);
    assert_eq!(text(cx), "my [dog]() ran");
    pick(cx, "my dog ran\nmore", 0, 14);
    click(cx, 7);
    assert_eq!(text(cx), "- my dog ran\n- more");
    click(cx, 7);
    assert_eq!(text(cx), "my dog ran\nmore");
    click(cx, 8);
    assert_eq!(text(cx), "1. my dog ran\n2. more");
    click(cx, 9);
    assert_eq!(text(cx), "- [ ] my dog ran\n- [ ] more");
    click(cx, 7);
    assert_eq!(text(cx), "- my dog ran\n- more");
    cx.simulate_keystrokes("secondary-z secondary-z secondary-z secondary-z secondary-z");
    assert_eq!(text(cx), "my dog ran\nmore");
    pick(cx, "above", 5, 0);
    click(cx, 10);
    cx.simulate_keystrokes("enter");
    assert!(text(cx).contains("|  |  |  |\n| --- | --- | --- |") || text(cx).contains("| --- |"), "{}", text(cx));
    assert!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).in_table()));
    cx.run_until_parked();
    let rows = |cx: &mut gpui::VisualTestContext| text(cx).lines().filter(|l| l.starts_with('|')).count();
    let columns = |cx: &mut gpui::VisualTestContext| {
        text(cx).lines().find(|l| l.starts_with('|')).unwrap().matches('|').count() - 1
    };
    let (r, c) = (rows(cx), columns(cx));
    click(cx, 7);
    assert_eq!((rows(cx), columns(cx)), (r + 1, c), "{:?}", text(cx));
    click(cx, 8);
    assert_eq!((rows(cx), columns(cx)), (r + 1, c + 1));
    click(cx, 9);
    click(cx, 10);
    assert_eq!((rows(cx), columns(cx)), (r, c));
    let all = buttons(cx);
    assert_eq!(all.len(), 11);
    cx.simulate_keystrokes("secondary-z");
    assert_eq!((rows(cx), columns(cx)), (r, c + 1));
    let mut seen = Vec::new();
    fold_panel(&shell, cx);
    for width in [1400., 900., 700., 600., 560., 480., 420., 320., 240.] {
        cx.simulate_resize(size(px(width), px(600.)));
        cx.run_until_parked();
        for _ in 0..2 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        let (shown, folded) =
            shell.read_with(cx, |s, cx| (s.pane().editor.read(cx).bar_shown(), s.pane().editor.read(cx).bar_folded()));
        let (counts, pane) = (cx.debug_bounds("counts").unwrap(), cx.debug_bounds("pane-0").unwrap());
        assert!(counts.left() >= pane.left() && counts.right() <= pane.right(), "{width}: {counts:?} {pane:?}");
        assert!(shown != folded, "{width}: the bar is there, or folded into a button: {shown} {folded}");
        if shown {
            let bar = cx.debug_bounds("format-bar").unwrap();
            assert!(
                bar.bottom() <= counts.top() && bar.left() >= pane.left() + px(8.) - px(0.5),
                "{width}: {bar:?} {counts:?} {pane:?}"
            );
            assert!(
                (pane.center().x - bar.center().x).abs() <= px(1.),
                "{width}: in the middle of the page {bar:?} {pane:?}"
            );
        } else {
            let toggle = cx.debug_bounds("format-toggle").unwrap();
            assert!(
                toggle.left() >= pane.left() && toggle.right() <= pane.right() && toggle.bottom() <= pane.bottom(),
                "{width}: {toggle:?} {pane:?}"
            );
            assert!(
                (toggle.center().x - pane.center().x).abs() <= px(1.),
                "{width}: the button is centred {toggle:?} {pane:?}"
            );
            pick(cx, "my dog ran", 3, 3);
            let at = cx.debug_bounds("format-toggle").unwrap().center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
            for _ in 0..2 {
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
            }
            assert!(
                shell.read_with(cx, |s, cx| s.pane().editor.read(cx).bar_shown()),
                "{width}: the button opens the bar"
            );
            let (bar, toggle) = (cx.debug_bounds("format-bar").unwrap(), cx.debug_bounds("format-toggle").unwrap());
            assert!(
                (bar.center().x - toggle.center().x).abs() <= px(1.)
                    || bar.left() <= pane.left() + px(9.)
                    || bar.right() >= pane.right() - px(9.),
                "{width}: the bar unfolds from its button {bar:?} {toggle:?}"
            );
            assert!(
                bar.left() >= pane.left()
                    && bar.right() <= pane.right()
                    && bar.bottom() <= toggle.top()
                    && bar.top() >= pane.top(),
                "{width}: {bar:?} {toggle:?} {pane:?}"
            );
            for name in NAMES {
                let button = cx.debug_bounds(name).unwrap();
                assert!(
                    bar.contains(&button.center()) && button.left() >= bar.left() && button.right() <= bar.right(),
                    "{width}: {name} {button:?} outside {bar:?}"
                );
            }
            click(cx, 0);
            assert_eq!((text(cx), selected(cx).as_str()), ("my **dog** ran".to_string(), "dog"), "{width}");
            click(cx, 0);
            assert_eq!(text(cx), "my dog ran", "{width}");
            let chevron = cx.debug_bounds("format-colors").unwrap().center();
            cx.simulate_click(chevron, gpui::Modifiers::none());
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let (pops, bar) = (cx.debug_bounds("format-swatches").unwrap(), cx.debug_bounds("format-bar").unwrap());
            assert!(
                pops.left() >= pane.left() && pops.right() <= pane.right() && pops.bottom() <= bar.top(),
                "{width}: {pops:?} {bar:?} {pane:?}"
            );
            let green = cx.debug_bounds("swatch-1").unwrap().center();
            cx.simulate_click(green, gpui::Modifiers::none());
            assert_eq!(text(cx), "my <mark class=\"green\">dog</mark> ran", "{width}");
            click(cx, 4);
            assert_eq!(text(cx), "my dog ran", "{width}");
            cx.simulate_keystrokes("escape");
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            assert!(
                shell.read_with(cx, |s, cx| !s.pane().editor.read(cx).bar_shown()
                    && s.pane().editor.read(cx).bar_folded()),
                "{width}"
            );
            assert_eq!(text(cx), "my dog ran");
        }
        seen.push(shown);
    }
    assert!(
        seen[0] && !seen[8] && seen.windows(2).all(|w| w[0] >= w[1]),
        "it folds from one edge only, never going back: {seen:?}"
    );
    cx.simulate_resize(size(px(1400.), px(600.)));
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-\\");
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let bars = shell.read_with(cx, |s, cx| s.panes.iter().filter(|p| p.editor.read(cx).bar_shown()).count());
    assert_eq!(bars, 1, "one bar for two panes");
    cx.dispatch_action(ClosePane);
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.panes.len()), 1);
    cx.simulate_resize(size(px(900.), px(600.)));
    cx.run_until_parked();
    let choose = |cx: &mut gpui::VisualTestContext, keys: &str| {
        shell.update_in(cx, |s, window, cx| s.choose_setting(Setting::Bar, window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    choose(cx, "down enter");
    assert!(shell.read_with(cx, |s, _| s.prefs.bar == "off" && !s.theme.bar));
    assert!(!shell.read_with(cx, |s, cx| s.pane().editor.read(cx).bar_shown()) && cx.debug_bounds("counts").is_some());
    assert!(config::load(config::File::Settings).contains("bar=off\n"));
    choose(cx, "up escape");
    assert!(shell.read_with(cx, |s, _| s.prefs.bar == "off"));
    choose(cx, "up enter");
    assert!(shell.read_with(cx, |s, cx| s.theme.bar && s.pane().editor.read(cx).bar_shown()));
    for (text, shown) in [("", true), ("bar=\n", true), ("bar=on\n", true), ("bar=zzz\n", true), ("bar=off\n", false)] {
        assert_eq!(Prefs::parse(text).bar != "off", shown, "{text:?}");
    }
    assert_eq!(Prefs::parse(&Prefs::parse("bar=off").to_text()).bar, "off");
    assert!(!Prefs::parse("").to_text().contains("bar="));
}

#[gpui::test]
fn a_tool_tab_ignores_template_inserts(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tpl-tool");
    fs::write(root.join("Notebook.md"), "# Notebook\n").unwrap();
    fs::write(root.join("Template.md"), "added").unwrap();
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Notebook.md"), window, cx));
    cx.run_until_parked();
    let text =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    shell.update(cx, |s, cx| s.insert_template(&root.join("Template.md"), cx));
    assert!(text(cx).contains("added"), "a note takes the template");
    let before = text(cx);
    shell.update(cx, |s, _| s.pane_mut().set_tool(Mode::Graph));
    shell.update(cx, |s, cx| s.insert_template(&root.join("Template.md"), cx));
    assert_eq!(text(cx), before, "a tool tab ignores it");
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Notebook.md"), window, cx));
}
