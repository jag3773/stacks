//! The menu bar of macOS: the menus every Mac app has, their labels from the table, and what they need that no
//! shortcut of Stacks does. gpui draws it on macOS only.

use super::*;
use gpui::{KeyContext, Menu, MenuItem, OsAction, SystemMenuType};

/// What the Edit menu does, wherever the keys are: the places of the shortcuts, each with its own actions.
#[derive(Clone, Copy)]
enum Edit {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    All,
}

/// The rows the menu bar adds. They are not commands of the palette: the window's own, and the Edit menu's, which
/// hand over to the action of what has the keys.
pub(super) fn rows() -> Vec<CommandSpec> {
    vec![
        s::<About>().does(|this, window, cx| this.set_help(true, window, cx)),
        s::<Minimize>().over(Over::All).does(|_, window, _| window.minimize_window()),
        s::<ZoomWindow>().over(Over::All).does(|_, window, _| window.zoom_window()),
        s::<ToggleFullScreen>().over(Over::All).does(|_, window, _| window.toggle_fullscreen()),
        s::<EditUndo>().over(Over::All).does(|_, window, cx| edit(Edit::Undo, window, cx)),
        s::<EditRedo>().over(Over::All).does(|_, window, cx| edit(Edit::Redo, window, cx)),
        s::<EditCut>().over(Over::All).does(|_, window, cx| edit(Edit::Cut, window, cx)),
        s::<EditCopy>().over(Over::All).does(|_, window, cx| edit(Edit::Copy, window, cx)),
        s::<EditPaste>().over(Over::All).does(|_, window, cx| edit(Edit::Paste, window, cx)),
        s::<EditSelectAll>().over(Over::All).does(|_, window, cx| edit(Edit::All, window, cx)),
    ]
}

fn edit(what: Edit, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(action) = target(what, &window.context_stack()) {
        window.dispatch_action(action, cx);
    }
}

/// The action that does `what` in the deepest place that has one: a field before the view that holds it.
fn target(what: Edit, stack: &[KeyContext]) -> Option<Box<dyn Action>> {
    let places = [ctx::LINE, ctx::EDITOR, ctx::SHEET, ctx::CANVAS, ctx::BASE, ctx::BOARD, ctx::PROPERTIES];
    stack
        .iter()
        .rev()
        .flat_map(|context| places.into_iter().filter(|place| context.contains(place)))
        .find_map(|place| in_place(what, place))
}

fn in_place(what: Edit, place: &str) -> Option<Box<dyn Action>> {
    Some(match (place, what) {
        (ctx::LINE, Edit::Cut) => Box::new(line::Cut),
        (ctx::LINE, Edit::Copy) => Box::new(line::Copy),
        (ctx::LINE, Edit::Paste) => Box::new(line::Paste),
        (ctx::LINE, Edit::All) => Box::new(line::SelectAll),
        // A gesture made on the board or on the card of the properties is the note's to undo.
        (ctx::EDITOR | ctx::BOARD | ctx::PROPERTIES, Edit::Undo) => Box::new(editor::Undo),
        (ctx::EDITOR | ctx::BOARD | ctx::PROPERTIES, Edit::Redo) => Box::new(editor::Redo),
        (ctx::EDITOR, Edit::Cut) => Box::new(editor::Cut),
        (ctx::EDITOR, Edit::Copy) => Box::new(editor::Copy),
        (ctx::EDITOR, Edit::Paste) => Box::new(editor::Paste),
        (ctx::EDITOR, Edit::All) => Box::new(editor::SelectAll),
        (ctx::SHEET, Edit::Undo) => Box::new(sheet::Undo),
        (ctx::SHEET, Edit::Redo) => Box::new(sheet::Redo),
        (ctx::SHEET, Edit::Cut) => Box::new(sheet::Cut),
        (ctx::SHEET, Edit::Copy) => Box::new(sheet::Copy),
        (ctx::SHEET, Edit::Paste) => Box::new(sheet::Paste),
        (ctx::SHEET, Edit::All) => Box::new(sheet::SelectAll),
        (ctx::CANVAS, Edit::Undo) => Box::new(canvas::Undo),
        (ctx::CANVAS, Edit::Redo) => Box::new(canvas::Redo),
        (ctx::CANVAS, Edit::Paste) => Box::new(canvas::Paste),
        (ctx::CANVAS, Edit::All) => Box::new(canvas::SelectAll),
        (ctx::BASE, Edit::Copy) => Box::new(base::CopyLinks),
        (ctx::BASE, Edit::All) => Box::new(base::SelectAll),
        _ => return None,
    })
}

/// The keys the menu bar shows and that are no shortcut of Stacks: those of every Mac app, and for the Edit menu
/// those in force in the notes (`bound`). In the window's context, and bound before the rest: a view's own key, or
/// one the person chose, wins. None elsewhere than on macOS.
pub(in crate::shell) fn bindings(bound: &[keys::Bind]) -> Vec<keys::Bind> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let at = Some(ctx::SHELL);
    let mut all = vec![
        keys::bind("cmd-h", &Hide, at),
        keys::bind("cmd-alt-h", &HideOthers, at),
        keys::bind("cmd-m", &Minimize, at),
        keys::bind("cmd-ctrl-f", &ToggleFullScreen, at),
    ];
    let edits: [(&dyn Action, &dyn Action); 6] = [
        (&editor::Undo, &EditUndo),
        (&editor::Redo, &EditRedo),
        (&editor::Cut, &EditCut),
        (&editor::Copy, &EditCopy),
        (&editor::Paste, &EditPaste),
        (&editor::SelectAll, &EditSelectAll),
    ];
    for (theirs, ours) in edits {
        let keys = bound.iter().find(|bind| bind.action == theirs.name()).map(|bind| &bind.keys);
        all.extend(keys.map(|keys| keys::bind(keys, ours, at)));
    }
    all
}

/// What the menu bar asks of the app itself, window or not.
pub(in crate::shell) fn listen(cx: &mut gpui::App) {
    if cfg!(target_os = "macos") {
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    }
}

/// Sets the menu bar. gpui reads the keys of the entries at that moment: to do again when they change.
pub(in crate::shell) fn show(cx: &mut gpui::App) {
    if cfg!(target_os = "macos") {
        cx.set_menus(menus());
    }
}

fn menus() -> Vec<Menu> {
    /// A command, under its label in the palette.
    fn item<A: Action + Default>() -> MenuItem {
        MenuItem::action(label::<A>(), A::default())
    }
    let line = MenuItem::separator;
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu::new(name).items(items);
    let system = |name: &'static str, action: OsAction| match action {
        OsAction::Undo => MenuItem::os_action(name, EditUndo, action),
        OsAction::Redo => MenuItem::os_action(name, EditRedo, action),
        OsAction::Cut => MenuItem::os_action(name, EditCut, action),
        OsAction::Copy => MenuItem::os_action(name, EditCopy, action),
        OsAction::Paste => MenuItem::os_action(name, EditPaste, action),
        OsAction::SelectAll => MenuItem::os_action(name, EditSelectAll, action),
    };
    vec![
        menu(
            "Stacks",
            vec![
                MenuItem::action(tr("About Stacks", "À propos de Stacks"), About),
                line(),
                MenuItem::action(tr("Settings…", "Réglages…"), OpenSettings),
                line(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                line(),
                MenuItem::action(tr("Hide Stacks", "Masquer Stacks"), Hide),
                MenuItem::action(tr("Hide Others", "Masquer les autres"), HideOthers),
                MenuItem::action(tr("Show All", "Tout afficher"), ShowAll),
                line(),
                item::<Quit>(),
            ],
        ),
        menu(
            tr("File", "Fichier"),
            vec![
                item::<NewNote>(),
                item::<NewFromTemplate>(),
                item::<NewDiagram>(),
                item::<NewBoard>(),
                item::<nav::NewFolder>(),
                line(),
                MenuItem::action(tr("Open a note…", "Ouvrir une note…"), OpenPalette),
                item::<Today>(),
                MenuItem::action(tr("Switch vault…", "Changer de coffre…"), OpenVault),
                line(),
                item::<ClosePane>(),
                item::<ReopenTab>(),
                line(),
                item::<RenameFile>(),
                MenuItem::action(tr("Move the file to the trash", "Mettre le fichier à la corbeille"), TrashFile),
                item::<nav::Reveal>(),
                line(),
                MenuItem::action(tr("Share / Export…", "Partager / Exporter…"), ShareDocument),
                item::<ExportPdf>(),
            ],
        ),
        menu(
            tr("Edit", "Édition"),
            vec![
                system(tr("Undo", "Annuler"), OsAction::Undo),
                system(tr("Redo", "Rétablir"), OsAction::Redo),
                line(),
                system(tr("Cut", "Couper"), OsAction::Cut),
                system(tr("Copy", "Copier"), OsAction::Copy),
                system(tr("Paste", "Coller"), OsAction::Paste),
                system(tr("Select All", "Tout sélectionner"), OsAction::SelectAll),
                line(),
                item::<editor::Find>(),
                item::<editor::FindReplace>(),
                item::<SearchVault>(),
            ],
        ),
        menu(
            tr("View", "Présentation"),
            vec![
                MenuItem::action(tr("Command palette…", "Palette des commandes…"), ToggleCommands),
                item::<TogglePanel>(),
                line(),
                item::<nav::ShowTree>(),
                item::<nav::ShowRecent>(),
                item::<nav::ShowGraph>(),
                item::<nav::ShowTags>(),
                item::<nav::ShowLinks>(),
                item::<nav::ShowCalendar>(),
                item::<ShowLibrary>(),
                line(),
                item::<ZoomIn>(),
                item::<ZoomOut>(),
                item::<ZoomReset>(),
                // macOS adds « Enter Full Screen » below: the menu does not say it twice.
            ],
        ),
        menu(
            tr("Go", "Aller"),
            vec![
                item::<GoBack>(),
                item::<GoForward>(),
                line(),
                item::<NextTab>(),
                item::<PrevTab>(),
                line(),
                item::<Outline>(),
                item::<RandomNote>(),
            ],
        ),
        // Named "Window", gpui hands it to macOS, which adds the entries it has for windows.
        menu(
            tr("Window", "Fenêtre"),
            vec![
                MenuItem::action(tr("Minimize", "Placer dans le Dock"), Minimize),
                MenuItem::action(tr("Zoom", "Réduire/agrandir"), ZoomWindow),
                line(),
                item::<SplitPane>(),
                item::<SplitDown>(),
            ],
        ),
        menu(
            tr("Help", "Aide"),
            vec![item::<OpenGuide>(), MenuItem::action(tr("Keyboard Shortcuts", "Raccourcis clavier"), ToggleHelp)],
        ),
    ]
}
