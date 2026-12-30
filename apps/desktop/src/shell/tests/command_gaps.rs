//! The commands of the palette that act on the file shown, those of the tabs, and what the help panel
//! does with a shortcut: it stays in sight, and a command without keys can be given some.

use super::*;

type Cx = gpui::VisualTestContext;

fn shows(cx: &mut Cx, action: &str) -> bool {
    cx.debug_bounds(leak(format!("command-{action}"))).is_some()
}

/// Types in the command palette, then runs the first command offered.
fn run(cx: &mut Cx, typed: &str) {
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input(typed);
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
}

fn open(shell: &Entity<Shell>, cx: &mut Cx, path: &Path) {
    shell.update_in(cx, |s, window, cx| {
        s.rescan(cx);
        s.open(path, window, cx);
    });
    settle(cx);
}

#[gpui::test]
fn the_palette_renames_and_trashes_the_file_shown(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "palette-file");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    fs::write(root.join("Beta.md"), "# Beta\n").unwrap();
    fs::write(root.join("t.csv"), "a,b\n").unwrap();
    open(&shell, cx, &root.join("Alpha.md"));
    run(cx, "renommer");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Gamma");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(root.join("Gamma.md").exists() && !root.join("Alpha.md").exists());
    // A table is a file too, and keeps its extension.
    open(&shell, cx, &root.join("t.csv"));
    run(cx, "renommer");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("u");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(root.join("u.csv").exists());
    // The trash takes the file shown and no other, even if it is among the rows marked in the tree; it
    // says so, with the same way back as from the tree.
    open(&shell, cx, &root.join("Beta.md"));
    cx.simulate_keystrokes("secondary-e");
    settle(cx);
    shell.update(cx, |s, _| {
        s.nav.set_sel(None);
        for name in ["Beta.md", "Gamma.md"] {
            let at = s.nav.rows().iter().position(|row| row.path == root.join(name)).unwrap();
            s.nav.mark(at, false);
        }
        assert_eq!(s.targets(&root.join("Beta.md")).len(), 2);
    });
    run(cx, "supprimer");
    assert!(!root.join("Beta.md").exists() && root.join("Gamma.md").exists());
    let undo = shell.read_with(cx, |s, _| s.toasts.iter().any(|t| t.text.contains("Mis à la corbeille")));
    assert!(undo);
    // A new note is no file yet: the menus and a chosen shortcut say so rather than do nothing.
    shell.update_in(cx, |s, window, cx| s.new_note_in(None, window, cx));
    settle(cx);
    cx.dispatch_action(crate::actions::RenameFile);
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.palette.is_none() && s.told(Tone::Info, "pas encore un fichier")));
}

#[gpui::test]
fn the_palette_lists_the_commands_of_the_tabs(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "palette-tabs");
    for name in ["Alpha", "Beta"] {
        fs::write(root.join(format!("{name}.md")), format!("# {name}\n")).unwrap();
        open(&shell, cx, &root.join(format!("{name}.md")));
    }
    cx.simulate_keystrokes("secondary-shift-p");
    for (typed, action) in [
        ("fermer l'onglet", "app::ClosePane"),
        ("rouvrir", "app::ReopenTab"),
        ("onglet suivant", "app::NextTab"),
        ("onglet précédent", "app::PrevTab"),
        ("source", "app::AddSource"),
    ] {
        cx.simulate_keystrokes("secondary-a backspace");
        cx.simulate_input(typed);
        settle(cx);
        assert!(shows(cx, action), "{typed:?} does not offer {action}");
    }
    // Its former name still finds it.
    cx.simulate_keystrokes("escape secondary-p");
    cx.simulate_input("référence");
    settle(cx);
    assert!(shows(cx, "app::AddSource"));
    cx.simulate_keystrokes("escape");
    let tabs = |cx: &mut Cx| {
        shell.read_with(cx, |s, cx| s.groups[0].tabs.iter().map(|&t| s.tab_name(t, cx)).collect::<Vec<_>>())
    };
    assert_eq!(tabs(cx), ["Alpha", "Beta"]);
    run(cx, "fermer l'onglet");
    assert_eq!(tabs(cx), ["Alpha"]);
    run(cx, "rouvrir");
    assert_eq!(tabs(cx), ["Alpha", "Beta"]);
    assert_eq!(command_table::label::<crate::actions::AddSource>(), "Ajouter une source");
}

/// Down in the help: the row picked is always in sight, whatever the section.
#[gpui::test]
fn the_help_follows_the_row_picked(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "help-follows");
    for width in [1000., 500.] {
        cx.simulate_resize(size(px(width), px(600.)));
        cx.simulate_keystrokes("f1");
        settle(cx);
        for step in 0..90 {
            cx.simulate_keystrokes("down");
            settle(cx);
            let sel = shell.read_with(cx, |s, _| s.help.sel).unwrap();
            let view = shell.read_with(cx, |s, _| s.help.scroll.bounds());
            let row = cx.debug_bounds(leak(format!("key-column-{sel}"))).unwrap_or_else(|| panic!("{sel} not drawn"));
            assert!(
                row.top() >= view.top() && row.bottom() <= view.bottom() + px(0.5),
                "{width}, step {step}, {sel}: {row:?} out of {view:?}"
            );
        }
        // Up from there, and the wheel stays free: a picked row does not hold the list.
        cx.simulate_keystrokes("up");
        settle(cx);
        shell.update(cx, |s, cx| {
            s.help.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        settle(cx);
        assert_eq!(shell.read_with(cx, |s, _| s.help.scroll.offset().y), px(0.));
        cx.simulate_keystrokes("escape");
        settle(cx);
    }
}

/// "A line without keys has no default shortcut. Any line that names an action can be given keys."
#[gpui::test]
fn a_command_without_keys_can_be_given_some(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "keyless");
    shell.update(cx, |s, cx| s.key_set("app::SaveLayout", "secondary-shift-u".into(), &[], cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-shift-u");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()), "the keys do nothing");
    // They are kept: the file is read back whole at the next launch.
    let written = platform::config::load(platform::config::File::Keys);
    let open = editable();
    let (changes, faults) = keys::read(&written, &defaults(), &|action| open.contains(action));
    assert_eq!((changes.len(), faults), (1, Vec::<String>::new()));
    // Taken, they are said to be.
    let bound = shell.read_with(cx, |s, _| s.bound.clone());
    assert_eq!(keys::clashes(&bound, &defaults(), "app::Today", "secondary-shift-u"), ["app::SaveLayout"]);
}

/// A page of its own hides the note: what acts on the file shown leaves that note alone, says why, and is not offered.
#[gpui::test]
fn a_note_under_a_list_or_health_page_is_not_the_file_shown(cx: &mut TestAppContext) {
    use crate::actions::{RenameFile, TrashFile};
    let (root, shell, cx, _config) = start(cx, "palette-covered");
    fs::create_dir(root.join("Autre")).unwrap();
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    let offered = |cx: &mut Cx| {
        let (list, _) = shell.update_in(cx, |s, window, cx| s.palette_commands(window, cx));
        ["app::RenameFile", "app::TrashFile", "nav::MoveTo", "nav::SetIcon"]
            .map(|name| list.iter().any(|command| command.action == name))
    };
    type Page = fn(&mut Shell, &mut Window, &mut Context<Shell>);
    let pages: [(&str, Page); 3] = [
        ("a folder", |s, window, cx| s.open_listing(s.vault.clone().unwrap().join("Autre"), window, cx)),
        ("the health", |s, window, cx| s.open_health(window, cx)),
        ("the settings", |s, window, cx| s.open_settings(None, window, cx)),
    ];
    for (what, page) in pages {
        open(&shell, cx, &root.join("Alpha.md"));
        assert_eq!(offered(cx), [true; 4], "on the note, before {what}");
        shell.update_in(cx, page);
        settle(cx);
        assert_eq!(offered(cx), [false; 4], "{what}");
        for action in [Box::new(TrashFile) as Box<dyn gpui::Action>, Box::new(RenameFile), Box::new(nav::MoveTo)] {
            let name = action.name();
            shell.update(cx, |s, _| s.toasts.clear());
            cx.update(|window, cx| window.dispatch_action(action, cx));
            settle(cx);
            assert!(root.join("Alpha.md").exists(), "{what}: {name} took the hidden note");
            let said =
                shell.read_with(cx, |s, _| s.palette.is_none() && s.told(Tone::Info, "Ouvrez d'abord un fichier"));
            assert!(said, "{what}: {name}");
        }
    }
}

/// Enter runs the first command found: the words of a harmless one do not lead to one that takes files or tabs away.
#[gpui::test]
fn enter_runs_what_the_words_say(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "palette-first");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    open(&shell, cx, &root.join("Alpha.md"));
    let first = |cx: &mut Cx, typed: &str| {
        cx.simulate_keystrokes("secondary-p");
        cx.simulate_input(typed);
        settle(cx);
        let runs = shell.read_with(cx, |s, cx| s.palette.as_ref().unwrap().read(cx).runs());
        cx.simulate_keystrokes("escape");
        settle(cx);
        runs.first().copied()
    };
    let mut found: Vec<_> = ["déplacer fichier", "déplacer le fichier", "fermer", "corbeille", "supprimer fichier"]
        .map(|typed| (typed, first(cx, typed)))
        .into();
    let english = ["move file", "move the file", "move file to", "close", "trash", "delete file"];
    logic::lang::in_english(|| found.extend(english.map(|typed| (typed, first(cx, typed)))));
    let wanted = [
        ("déplacer fichier", "nav::MoveTo"),
        ("déplacer le fichier", "nav::MoveTo"),
        ("fermer", "app::ClosePane"),
        ("corbeille", "app::RestoreTrash"),
        ("supprimer fichier", "app::TrashFile"),
        ("move file", "nav::MoveTo"),
        ("move the file", "nav::MoveTo"),
        ("move file to", "nav::MoveTo"),
        ("close", "app::ClosePane"),
        ("trash", "app::RestoreTrash"),
        ("delete file", "app::TrashFile"),
    ];
    assert_eq!(found, wanted.map(|(typed, runs)| (typed, Some(runs))));
}
