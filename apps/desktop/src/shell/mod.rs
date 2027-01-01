//! The window: it owns the panes and the views, routes their events, runs the commands, and
//! keeps the vault, the settings and the history. One `impl Shell` per subject, in the files of
//! this folder.

mod bases;
mod board;
mod capture;
mod command_table;
mod diagrams;
mod docks;
mod documents;
mod drops;
mod files;
mod glance;
mod habits;
mod health;
mod help;
mod indexing;
mod joining;
mod keymap;
mod layouts;
mod library;
mod library_add;
mod library_auto;
mod library_batch;
mod library_citations;
mod library_cite;
mod library_command;
mod library_dialog;
mod library_export;
mod library_health;
mod library_health_rows;
mod library_import;
mod library_inbox;
mod library_jobs;
mod library_menu;
mod library_merge;
mod library_notes;
mod library_pdf;
mod library_places;
mod library_repair;
mod library_settings;
mod library_settings_edit;
mod library_settings_table;
mod library_settings_view;
mod library_tablet;
mod library_upkeep;
mod library_watch;
mod library_work;
mod linked;
mod listing;
mod lookups;
mod menu;
mod missing;
mod note_card;
mod notes;
mod opening;
mod palette_open;
mod pane;
mod places;
mod print;
mod rail;
mod renames;
mod render;
mod replacing;
mod search;
mod settings;
mod settings_page;
mod sharing;
mod shelf;
mod sidebar;
mod status;
mod sync;
mod sync_access;
mod sync_hand;
mod sync_lists;
mod sync_live;
mod sync_page;
mod sync_pairing;
mod sync_setup;
mod sync_state;
mod sync_turn;
mod tables;
mod tabs;
mod templates;
mod toasts;
mod travel;
mod updates;
mod vaults;
mod vim;
mod window_size;

use capture::*;
use drops::*;
use help::*;
use keymap::*;
use pane::*;
use platform::config;
use toasts::*;

use crate::actions::*;
use crate::ui::keys::{self, MOD};
use crate::ui::{
    self,
    assets::{Assets, FAMILIES, init_fonts, logo},
    line,
    theme::{Page, THEMES, Theme, Wide},
    widgets::{drag_window, icon_button, keycaps},
};
use crate::views::{base, canvas, editor, field, graph, kanban, nav, palette, properties, sheet, viewer};
use logic::lang::{date_name, time_name, tr};
use logic::{
    self, commands, diagram, embed, history, import,
    layout::{self, Node, Side, Zone},
    markdown,
    prefs::Prefs,
    recall, table,
};
use platform::{
    self,
    clock::{clock, today},
    figure, git, update,
};
use store::vault;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use gpui::{
    Animation, AnimationExt, App, Bounds, ClipboardItem, Context, CursorStyle, Decorations, Div, Entity, FocusHandle,
    Focusable, KeyBinding, MouseButton, MouseMoveEvent, ObjectFit, PathPromptOptions, Pixels, Point, ResizeEdge, Size,
    Stateful, Task, TitlebarOptions, Transformation, Window, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowHandle, WindowOptions, div, ease_out_quint, img, percentage, point, prelude::*, px, size,
    svg,
};

use canvas::{Canvas, CanvasEvent};
use diagram::Diagram;
use editor::{Chrome, Editor, EditorEvent};
use graph::{Graph, GraphEvent};
use history::{History, Place, Shown};
use logic::note::Note;
use markdown::Link;
use nav::{Mode, Nav, Panel};
use palette::{Entry, Palette, PaletteEvent, Setting, TemplateAct};
use sheet::{Pick, Sheet, SheetEvent};
use table::{Encoding, Format, Style};

/// The icon grid: where it opens, for which item, the cell the keys are on (0: no icon), and what
/// had the focus before it.
struct IconPick {
    at: Point<Pixels>,
    path: PathBuf,
    chosen: usize,
    back: Option<FocusHandle>,
}

struct Shell {
    /// Every tab of the window, shown or not; `active` is the one that last got focus.
    panes: Vec<Pane>,
    active: usize,
    /// The panes as the user sees them: one, or two side by side, each with its tabs.
    groups: Vec<Group>,
    /// Files of the tabs closed, to reopen them (most recent last).
    closed: Vec<PathBuf>,
    /// The tab under the pointer: it shows its cross.
    tab_hover: Option<usize>,
    /// How the panes (`groups`, by index) are arranged: rows and columns with their shares.
    layout: Node,
    /// The border being dragged: the split (its path in `layout`) and the child it follows.
    pane_drag: Option<(Vec<usize>, usize)>,
    /// The pane on the whole window; the others keep what they hold, out of sight.
    zoomed: Option<usize>,
    /// Space the panes take, recorded when they are drawn.
    pane_box: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// While a tab or a file from the tree is dragged over a pane: that pane, and where in it.
    pane_aim: Option<(usize, Zone)>,
    /// While a tab is dragged over a tab bar: that pane, and the place it would take.
    tab_aim: Option<(usize, usize)>,
    /// While a tool's header is dragged: the dock and the place it would take, and whether a
    /// header is being dragged at all (an empty right dock then offers a place to drop it).
    tool_aim: Option<docks::ToolAim>,
    tool_drag: bool,
    /// System files hover over the window: where they would go.
    drop_aim: Option<DropAim>,
    /// Test: the attachments the system was asked to open.
    #[cfg(test)]
    opened: Vec<PathBuf>,
    /// Test: keep the drop label without a real drag in progress.
    #[cfg(test)]
    keep_aim: bool,
    /// The vault the config points to when it is no longer there: the welcome page says so, until a vault is opened.
    lost: Option<PathBuf>,
    /// Test: the window buttons are drawn by the app, as on Linux, whatever the test platform says.
    #[cfg(test)]
    client: bool,
    /// The active pane changed without input following: the next render gives it focus.
    grab: bool,
    /// A git sync is in progress: only one at a time.
    syncing: bool,
    /// The last sync failed: the rail's sync button says so until one succeeds.
    sync_broken: bool,
    /// Stacks Sync of the open vault (`sync_live.rs`); the two above are of git.
    stacks: sync_live::StacksSync,

    /// The pane arrangement as saved (file `panes`).
    panes_saved: String,
    focus: FocusHandle,
    nav: Nav,
    graph: Entity<Graph>,
    /// Notes or their links changed since the graph was last computed.
    graph_stale: bool,
    /// The vault health page: a scan is running, the index changed since the last one began, and
    /// the dot its command wears in the palette.
    health_running: bool,
    health_stale: bool,
    health_dot: health::Dot,
    palette: Option<Entity<Palette>>,
    dialog: Option<library_dialog::OpenDialog>,
    /// What is under a dialog and round it: the keys are in it while there is one.
    dialog_area: FocusHandle,
    vault: Option<PathBuf>,
    /// The first read of the vault is still running: the watcher waits for it, rather than read
    /// every note a second time next to it.
    scanning: bool,
    /// The vault's index, and what it has still to look at.
    indexing: indexing::Indexing,
    /// The research library, over the same index.
    library: shelf::OpenLibrary,
    /// The list views (`.base`) of the window.
    lists: bases::Lists,
    /// Files changing name in the background, from and to.
    moving: Vec<(PathBuf, PathBuf)>,
    /// The vault's notes, the most recently written first, without their text (`Note::body` is `None`).
    notes: Vec<Note>,
    /// Vault folders, including those that contain no note.
    dirs: Vec<PathBuf>,
    /// Vault files that are not notes: images and tables (CSV, TSV).
    images: Vec<PathBuf>,
    /// Folders and notes of the vault that could not be read at the last scan, and why; the root itself
    /// when the whole vault cannot be read.
    unreadable: vault::Unreadable,
    /// Tree context menu, if open.
    menu: Option<nav::Menu>,
    /// The open menu has the keys: arrows, Enter, Escape.
    menu_focus: FocusHandle,
    /// Open notes, most recent first.
    recent: Vec<PathBuf>,
    save_gen: usize,
    /// Last replace across the vault, to undo it: each rewritten note, its text
    /// before and after.
    swapped: Vec<(PathBuf, String, String)>,
    /// What the vault's Obsidian settings say (`habits.rs`).
    habits: std::rc::Rc<logic::obsidian::Habits>,
    /// The last merge of two notes, to undo it (`joining.rs`).
    merged: Option<store::relink::Merged>,
    /// The vault search of the panel, once opened.
    vault_find: Option<search::VaultFind>,
    /// What was read off the UI thread for the panels (`lookups.rs`).
    backlinks: lookups::Backlinks,
    glance: glance::Glance,
    properties: note_card::PropertyNames,
    vim: vim::Vim,
    fronts: lookups::Fronts,
    /// The search of the words typed in the palette; dropped, its answer is lost.
    palette_search: Option<Task<()>>,
    /// Icons of the vault's notes, files and folders (see `vault::load_icons`).
    icons: std::collections::HashMap<PathBuf, String>,
    /// Icon picker grid, if open.
    icon_pick: Option<IconPick>,
    /// The comments panel was closed: it waits to be asked for again.
    comments_shut: bool,
    /// Scroll of the comments column, and the comment it last showed (the caret's).
    comments_scroll: gpui::ScrollHandle,
    comments_seen: Option<usize>,
    /// Status messages shown, oldest to newest.
    toasts: Vec<Toast>,
    /// Number of the last message, to remove the right one when it expires.
    toasted: usize,
    /// A starting point asked for from the library of a canvas, to open when the window is drawn.
    template: Option<usize>,
    /// Newer version than the running one, found on GitHub.
    update: Option<update::Release>,
    /// Its install is in progress.
    updating: bool,
    title: String,
    /// The size of the window, to open at it next time.
    window_size: window_size::WindowSize,
    prefs: Prefs,
    theme: Theme,
    /// Hovered window edge (resizing without system decorations).
    edge: Option<ResizeEdge>,
    copied: bool,
    /// The help panel, open or not.
    help: Help,
    /// The settings page: its section, search and picked row (the tab itself is `Shown::Settings`).
    settings: settings_page::SettingsPage,
    /// What was shown, for "back" and "forward".
    history: History,
    /// The vaults opened so far (`logic::vaults`), and the back and forward of those left in this session.
    vaults: Vec<logic::vaults::Known>,
    histories: std::collections::HashMap<PathBuf, History>,
    /// The bindings in effect, and what the user changed in the default shortcuts.
    bound: Vec<keys::Bind>,
    changes: keys::Changes,
}

/// The active pane is the one the palette, the tree and the shortcuts act on (`pane`,
/// `pane_mut`). What holds for every pane goes through `each_pane`, what targets one through
/// `in_pane`.
impl Shell {
    fn pane(&self) -> &Pane {
        &self.panes[self.active]
    }

    fn pane_mut(&mut self) -> &mut Pane {
        &mut self.panes[self.active]
    }
}

impl Shell {
    fn new(vault: Option<PathBuf>, recent: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = Prefs::parse(&config::load(config::File::Settings));
        let theme = Theme::of(&prefs, window.appearance());
        let pane = Self::new_pane(theme, window, cx);
        cx.observe_window_appearance(window, |this, window, cx| this.restyle(window, cx)).detach();
        // Whatever the shell changes ends in a `notify`: the state that follows from it is settled
        // there (`sync_after_change`), never while drawing.
        cx.observe_in(&cx.entity(), window, |this, _, window, cx| this.sync_after_change(window, cx)).detach();
        // Nothing holds input anymore (the tab that had it is gone from the screen): it goes back to the active pane.
        cx.observe_window_bounds(window, |this, window, cx| {
            this.follow_size(window, cx);
            this.sync_after_change(window, cx);
        })
        .detach();
        // A key, whatever it does, takes the preview of a link away.
        cx.observe_keystrokes(|this, _, _, cx| {
            if this.glance.card.is_some() {
                this.close_glance(cx);
            }
        })
        .detach();
        cx.on_focus_lost(window, |this, window, cx| {
            this.sync_after_change(window, cx);
            // The view that held input is released after this callback: a second pass finds its
            // focus handle gone, and gives input to the note.
            cx.defer_in(window, |this, window, cx| this.sync_after_change(window, cx));
        })
        .detach();
        let shell = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |this, cx| {
                    this.keep_size(Some(window));
                    this.may_close_window(window, cx)
                })
                .unwrap_or(true)
        });
        cx.on_app_quit(|this, cx| {
            this.keep_size(None);
            this.each_pane(|this| {
                this.keep_card(cx);
                this.flush_one(cx);
                this.settle_title(true, cx);
                this.leave(cx);
            });
            this.stacks = Default::default();
            async {}
        })
        .detach();

        let nav = Nav::new(cx.focus_handle());
        // The graph shares the panel's focus: the same keys navigate it.
        let graph = cx.new(|_| Graph::new(nav.focus().clone(), theme));
        cx.subscribe_in(&graph, window, |this, _, event, window, cx| match event {
            GraphEvent::Select(path) => this.select_from_graph(path, window, cx),
            GraphEvent::Open(path) => this.open_from_nav(path, window, cx),
        })
        .detach();

        let mut this = Self {
            panes: vec![pane],
            active: 0,
            groups: vec![Group::of(0)],
            closed: Vec::new(),
            tab_hover: None,
            layout: Node::default(),
            pane_drag: None,
            zoomed: None,
            pane_box: Default::default(),
            pane_aim: None,
            tab_aim: None,
            tool_aim: None,
            tool_drag: false,
            drop_aim: None,
            #[cfg(test)]
            opened: Vec::new(),
            #[cfg(test)]
            keep_aim: false,
            lost: None,
            #[cfg(test)]
            client: false,
            grab: false,
            panes_saved: String::new(),
            syncing: false,
            sync_broken: false,
            stacks: Default::default(),

            focus: cx.focus_handle(),
            menu_focus: cx.focus_handle(),
            nav,
            graph,
            graph_stale: true,
            health_running: false,
            health_stale: true,
            health_dot: health::Dot::default(),
            palette: None,
            dialog: None,
            dialog_area: cx.focus_handle(),
            vault: None,
            scanning: false,
            indexing: Default::default(),
            library: Default::default(),
            moving: Vec::new(),
            notes: Vec::new(),
            dirs: Vec::new(),
            images: Vec::new(),
            unreadable: Vec::new(),
            menu: None,
            recent: Vec::new(),
            save_gen: 0,
            swapped: Vec::new(),
            habits: Default::default(),
            merged: None,
            vault_find: None,
            glance: Default::default(),
            backlinks: Default::default(),
            properties: Default::default(),
            vim: Default::default(),
            fronts: Default::default(),
            palette_search: None,
            icons: Default::default(),
            icon_pick: None,
            comments_shut: false,
            comments_scroll: gpui::ScrollHandle::new(),
            comments_seen: None,
            toasts: Vec::new(),
            toasted: 0,
            template: None,
            lists: Default::default(),
            update: None,
            updating: false,
            title: String::new(),
            window_size: window_size::WindowSize::new(window),
            prefs,
            theme,
            edge: None,
            copied: false,
            help: Help::default(),
            settings: settings_page::SettingsPage::new(cx),
            history: History::default(),
            vaults: logic::vaults::read(&config::load(config::File::Vaults)),
            histories: Default::default(),
            bound: defaults(),
            changes: keys::Changes::new(),
        };
        match vault {
            Some(root) => {
                this.set_vault(root.clone(), window, cx);
                this.recent = recent.into_iter().filter(|p| p.is_file()).collect();
                // The tabs of last time, those whose file is still there; the older formats left
                // the first pane to the most recent note.
                let panes = config::load(config::File::Panes);
                let (tree, saved) = read_panes(&panes);
                this.restore_panes(tree, saved, panes.starts_with("v3 "), &root, window, cx);
                this.panes_saved = this.panes_state();
                if this.nav.panel() == Panel::Full {
                    window.focus(this.nav.focus(), cx);
                }
            }
            None => window.focus(&this.focus, cx),
        }
        this.watch(cx);
        this.listen(window, cx);
        this.sync_after_change(window, cx);
        this.check_updates(cx);
        let weak = cx.weak_entity();
        this.help.key_tap = Some(cx.intercept_keystrokes(move |event, window, cx| {
            // Escape in the middle of a drag: nothing moves (before any binding takes the key).
            if event.keystroke.key == "escape" && cx.has_active_drag() {
                cx.stop_active_drag(window);
                let _ = weak.update(cx, |this, cx| {
                    (this.pane_aim, this.tab_aim, this.tool_aim, this.tool_drag) = (None, None, None, false);
                    cx.notify();
                });
                return cx.stop_propagation();
            }
            if weak.update(cx, |this, cx| this.key_pressed(&event.keystroke, cx)).unwrap_or(false) {
                cx.stop_propagation();
            }
        }));
        // Changed shortcuts; a faulty line of the file is dropped and reported.
        let open = editable();
        let (changes, faults) =
            keys::read(&config::load(config::File::Keys), &this.bound, &|action| open.contains(action));
        if !changes.is_empty() {
            this.changes = changes;
            this.rebind(cx);
        }
        if let Some(first) = faults.first() {
            let more = if faults.len() > 1 { format!(" (+{})", faults.len() - 1) } else { String::new() };
            this.say(
                Tone::Failed,
                format!(
                    "{} {first}{more}",
                    tr("Shortcut ignored in the keys file:", "Raccourci ignoré dans le fichier keys :")
                ),
                cx,
            );
        }
        this
    }
}

/// Opens the main window, or the quick-capture window with `--capture`.
pub fn run() {
    #[cfg(target_os = "linux")]
    platform::skip_absent_nvidia_driver();
    gpui_platform::application().with_assets(Assets).run(|cx: &mut App| {
        bind_keys(cx);
        init_fonts(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let (vault, recent) = config::load_config();
        let lost = vault.clone().filter(|v| !v.is_dir());
        let vault = vault.filter(|v| v.is_dir());
        // `stacks --capture`: the input line alone, in a small undecorated window.
        // Without a chosen vault, the app opens as usual to ask for one.
        if let Some(root) = vault.clone().filter(|_| std::env::args().any(|arg| arg == "--capture")) {
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(560.), px(96.)), cx))),
                    titlebar: None,
                    app_id: Some("io.github.jag3773.Stacks".into()),
                    window_decorations: Some(WindowDecorations::Client),
                    window_background: WindowBackgroundAppearance::Transparent,
                    is_resizable: false,
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| Capture::new(root, window, cx)),
            );
            return show(opened, cx);
        }
        let bounds = window_size::opening_bounds(cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("Stacks".into()), ..Default::default() }),
                // Must match the .desktop file name for the desktop to associate the icon.
                app_id: Some("io.github.jag3773.Stacks".into()),
                // On Linux the app draws its title bar. Asking for
                // `Server` does not work on GNOME/Wayland, which provides none
                // while gpui 0.2 still believes it is decorated. macOS and Windows
                // ignore the request and keep their native bar.
                window_decorations: Some(WindowDecorations::Client),
                window_background: WindowBackgroundAppearance::Transparent,
                window_min_size: Some(window_size::LEAST),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| {
                    let mut shell = Shell::new(vault, recent, window, cx);
                    shell.lost = lost;
                    shell
                })
            },
        );
        show(opened, cx);
    });
}

/// Brings the app to the front once its window is open. Without a window there is no app: it stops.
fn show<V: 'static>(opened: Task<gpui::Result<WindowHandle<V>>>, cx: &mut App) {
    cx.spawn(async move |cx| {
        opened.await.expect("the window did not open");
        cx.update(|cx| cx.activate(true));
    })
    .detach();
}

#[cfg(test)]
mod tests;
