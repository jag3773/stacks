//! The menu bar of a Mac: what it holds, where its entries act, and what they close.

use super::mac_keys::{Cx, note, open};
use super::*;
use gpui::OwnedMenuItem;

/// The name of an action, by the entry of the menu bar that runs it.
fn entries(cx: &mut Cx) -> Vec<(String, String, Box<dyn gpui::Action>)> {
    let menus = cx.update(|_, cx| cx.get_menus()).unwrap();
    menus
        .into_iter()
        .flat_map(|menu| {
            let title = menu.name.to_string();
            menu.items.into_iter().filter_map(move |item| match item {
                OwnedMenuItem::Action { name, action, .. } => Some((title.clone(), name.to_string(), action)),
                _ => None,
            })
        })
        .collect()
}

/// Chooses an entry of the menu bar, as macOS does: the action goes to what has the keys.
fn choose(cx: &mut Cx, title: &str, name: &str) {
    let (.., action) = entries(cx).into_iter().find(|(menu, entry, _)| menu == title && entry == name).unwrap();
    cx.update(|window, cx| window.dispatch_action(action, cx));
    settle(cx);
}

#[gpui::test]
fn the_menu_bar_has_the_menus_of_a_mac_app(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-menus");
    fs::write(root.join("Alpha.md"), "# Alpha\n\nmot").unwrap();
    open(&shell, cx, &root.join("Alpha.md"));
    let menus: Vec<String> =
        cx.update(|_, cx| cx.get_menus()).unwrap().iter().map(|menu| menu.name.to_string()).collect();
    assert_eq!(menus, ["Stacks", "Fichier", "Édition", "Présentation", "Aller", "Fenêtre", "Aide"]);
    // On a note, no entry is greyed out: each has something that answers it.
    for (menu, name, action) in entries(cx) {
        assert!(cx.update(|window, cx| window.is_action_available(action.as_ref(), cx)), "{menu} › {name}");
    }
    // The keys read beside the entries are those in force.
    let keys = |cx: &mut Cx, action: &dyn gpui::Action| cx.update(|_, cx| keys::of(cx, action));
    for (menu, name, wanted) in [
        ("Stacks", "Masquer Stacks", "secondary-h"),
        ("Stacks", "Réglages…", "secondary-,"),
        ("Fichier", "Fermer l'onglet", "secondary-w"),
        ("Édition", "Annuler", "secondary-z"),
        ("Édition", "Coller", "secondary-v"),
        ("Fenêtre", "Placer dans le Dock", "secondary-m"),
    ] {
        let (.., action) = entries(cx).into_iter().find(|(m, n, _)| m == menu && n == name).expect(name);
        assert_eq!(keys(cx, action.as_ref()), keys::show(wanted), "{menu} › {name}");
    }
    // A changed shortcut shows in the menu too.
    shell.update(cx, |s, cx| s.key_set("editor::Undo", "secondary-shift-u".into(), &[], cx));
    let (.., undo) = entries(cx).into_iter().find(|(_, name, _)| name == "Annuler").unwrap();
    assert_eq!(keys(cx, undo.as_ref()), keys::show("secondary-shift-u"));
    choose(cx, "Stacks", "À propos de Stacks");
    assert!(shell.read_with(cx, |s, _| s.help.open));
}

/// Cut, Copy, Paste, Undo and Select All of the menu bar act on what has the keys: a note, a field, a table.
#[gpui::test]
fn the_edit_menu_acts_where_the_keys_are(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-edit-menu");
    fs::write(root.join("Alpha.md"), "mot").unwrap();
    fs::write(root.join("t.csv"), "a,b\n1,2\n").unwrap();
    let copied = |cx: &mut Cx| cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
    open(&shell, cx, &root.join("Alpha.md"));
    choose(cx, "Édition", "Tout sélectionner");
    choose(cx, "Édition", "Couper");
    assert_eq!((copied(cx), note(&shell, cx)), ("mot".to_string(), String::new()));
    choose(cx, "Édition", "Annuler");
    assert_eq!(note(&shell, cx), "mot");
    // The palette's field takes the text, not the note under it.
    cx.simulate_keystrokes("secondary-p");
    choose(cx, "Édition", "Coller");
    choose(cx, "Édition", "Coller");
    choose(cx, "Édition", "Tout sélectionner");
    choose(cx, "Édition", "Copier");
    assert_eq!((copied(cx), note(&shell, cx)), ("motmot".to_string(), "mot".to_string()));
    cx.simulate_keystrokes("escape");
    // A table: its cells.
    open(&shell, cx, &root.join("t.csv"));
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().expect("the table is shown"));
    shell.update_in(cx, |s, window, cx| window.focus(&s.shown_sheet().unwrap().focus_handle(cx), cx));
    settle(cx);
    choose(cx, "Édition", "Tout sélectionner");
    choose(cx, "Édition", "Copier");
    assert_eq!(copied(cx), "a\tb\n1\t2");
    choose(cx, "Édition", "Couper");
    assert_eq!(sheet.read_with(cx, |s, _| s.table().row(1).join("|")), "|");
    choose(cx, "Édition", "Annuler");
    assert_eq!(sheet.read_with(cx, |s, _| s.table().row(1).join("|")), "1|2");
}

/// macOS adds « Enter Full Screen » to the View menu: ours is not there a second time, and its key works.
#[gpui::test]
fn full_screen_is_in_the_menu_once(cx: &mut TestAppContext) {
    let (_root, _shell, cx, _config) = start(cx, "mac-full-screen");
    cx.simulate_keystrokes("cmd-ctrl-f");
    assert!(cx.update(|window, _| window.is_fullscreen()));
    let ours: Vec<_> = entries(cx)
        .into_iter()
        .filter(|(.., action)| action.name() == "app::ToggleFullScreen")
        .map(|(menu, name, _)| format!("{menu} › {name}"))
        .collect();
    assert!(ours.is_empty(), "{ours:?}");
}

/// The guide is in the Help menu, and the palette has it.
#[gpui::test]
fn the_help_menu_opens_the_guide(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "mac-guide");
    let (list, _) = shell.update_in(cx, |s, window, cx| s.palette_commands(window, cx));
    assert!(list.iter().any(|command| command.label == "Guide de Stacks"));
    choose(cx, "Aide", "Guide de Stacks");
    assert_eq!(cx.opened_url().as_deref(), Some(crate::shell::settings_page::GUIDE));
}

/// The Edit and Window menus act in a dialog, on its fields; the other menus wait for it to be answered.
#[gpui::test]
fn the_edit_menu_acts_in_a_dialog(cx: &mut TestAppContext) {
    use crate::views::library::add::Add;
    let (_root, shell, cx, _config) = start(cx, "mac-dialog");
    cx.dispatch_action(crate::actions::AddSource);
    settle(cx);
    let text = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.dialog_of::<Add>().unwrap().read(cx).text(cx));
    cx.write_to_clipboard(ClipboardItem::new_string("Quiet Harbours".into()));
    choose(cx, "Édition", "Coller");
    assert_eq!(text(cx), "Quiet Harbours");
    choose(cx, "Édition", "Tout sélectionner");
    choose(cx, "Édition", "Couper");
    assert_eq!(text(cx), "");
    cx.simulate_keystrokes("cmd-ctrl-f");
    assert!(cx.update(|window, _| window.is_fullscreen()));
    choose(cx, "Stacks", "Réglages…");
    choose(cx, "Stacks", "À propos de Stacks");
    assert!(!shell.read_with(cx, |s, _| s.pane().settings() || s.help.open));
}

/// A menu's command, chosen while a list is open over the page: the list closes, and the command has the page and the
/// keys. What the list showed as a preview is taken back.
#[gpui::test]
fn a_menu_closes_the_list_over_the_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-lists");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    open(&shell, cx, &root.join("Alpha.md"));
    type Open = fn(&mut Shell, &mut Window, &mut Context<Shell>);
    let background = |cx: &mut Cx| shell.read_with(cx, |s, _| s.theme.bg);
    let theme = background(cx);
    let lists: [(&str, Open); 4] = [
        ("the palette", |s, window, cx| s.show_palette("", window, cx)),
        ("the commands", |s, window, cx| s.open_commands(window, cx)),
        ("the themes", |s, window, cx| s.choose_setting(Setting::Theme, window, cx)),
        ("a question", |s, window, cx| s.name_vault(window, cx)),
    ];
    for (what, list) in lists {
        shell.update_in(cx, list);
        settle(cx);
        cx.simulate_keystrokes("down");
        settle(cx);
        assert!(shell.read_with(cx, |s, _| s.palette.is_some()), "{what}");
        choose(cx, "Stacks", "Réglages…");
        let seen = shell.update_in(cx, |s, window, _| {
            (s.palette.is_none(), s.pane().settings(), s.settings.focus.is_focused(window))
        });
        assert_eq!(seen, (true, true, true), "{what}");
        assert_eq!(background(cx), theme, "{what}");
        choose(cx, "Fichier", "Fermer l'onglet");
        assert!(!shell.read_with(cx, |s, _| s.pane().settings()));
    }
    // A command that opens a list takes the place of the one there.
    shell.update_in(cx, |s, window, cx| s.name_vault(window, cx));
    settle(cx);
    choose(cx, "Présentation", "Palette des commandes…");
    assert!(cx.update(|_, cx| !shell.read(cx).palette.as_ref().unwrap().read(cx).runs().is_empty()));
    // Tab stays in the list.
    cx.simulate_keystrokes("tab");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
}
