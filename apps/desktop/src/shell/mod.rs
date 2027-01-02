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
    prefs::{Prefs, Updates},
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

struct IconPick {
    at: Point<Pixels>,
    path: PathBuf,
    chosen: usize,
    back: Option<FocusHandle>,
}

struct Shell {
    panes: Vec<Pane>,
    active: usize,
    groups: Vec<Group>,
    closed: Vec<PathBuf>,
    tab_hover: Option<usize>,
    layout: Node,
    pane_drag: Option<(Vec<usize>, usize)>,
    zoomed: Option<usize>,
    pane_box: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pane_aim: Option<(usize, Zone)>,
    tab_aim: Option<(usize, usize)>,
    tool_aim: Option<docks::ToolAim>,
    tool_drag: bool,
    drop_aim: Option<DropAim>,
    #[cfg(test)]
    opened: Vec<PathBuf>,
    #[cfg(test)]
    keep_aim: bool,
    lost: Option<PathBuf>,
    #[cfg(test)]
    client: bool,
    grab: bool,
    syncing: bool,
    sync_broken: bool,
    stacks: sync_live::StacksSync,

    panes_saved: String,
    focus: FocusHandle,
    nav: Nav,
    graph: Entity<Graph>,
    graph_stale: bool,
    health_running: bool,
    health_stale: bool,
    health_dot: health::Dot,
    palette: Option<Entity<Palette>>,
    dialog: Option<library_dialog::OpenDialog>,
    dialog_area: FocusHandle,
    vault: Option<PathBuf>,
    scanning: bool,
    indexing: indexing::Indexing,
    library: shelf::OpenLibrary,
    lists: bases::Lists,
    moving: Vec<(PathBuf, PathBuf)>,
    notes: Vec<Note>,
    dirs: Vec<PathBuf>,
    images: Vec<PathBuf>,
    unreadable: vault::Unreadable,
    menu: Option<nav::Menu>,
    menu_focus: FocusHandle,
    recent: Vec<PathBuf>,
    save_gen: usize,
    swapped: Vec<(PathBuf, String, String)>,
    habits: std::rc::Rc<logic::obsidian::Habits>,
    merged: Option<store::relink::Merged>,
    vault_find: Option<search::VaultFind>,
    backlinks: lookups::Backlinks,
    glance: glance::Glance,
    properties: note_card::PropertyNames,
    vim: vim::Vim,
    fronts: lookups::Fronts,
    palette_search: Option<Task<()>>,
    icons: std::collections::HashMap<PathBuf, String>,
    icon_pick: Option<IconPick>,
    comments_shut: bool,
    comments_scroll: gpui::ScrollHandle,
    comments_seen: Option<usize>,
    toasts: Vec<Toast>,
    toasted: usize,
    template: Option<usize>,
    update: Option<update::Release>,
    updating: bool,
    update_job: updates::Job,
    title: String,
    window_size: window_size::WindowSize,
    prefs: Prefs,
    theme: Theme,
    edge: Option<ResizeEdge>,
    copied: bool,
    help: Help,
    settings: settings_page::SettingsPage,
    history: History,
    vaults: Vec<logic::vaults::Known>,
    histories: std::collections::HashMap<PathBuf, History>,
    bound: Vec<keys::Bind>,
    changes: keys::Changes,
}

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
        cx.observe_in(&cx.entity(), window, |this, _, window, cx| this.sync_after_change(window, cx)).detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            this.follow_size(window, cx);
            this.sync_after_change(window, cx);
        })
        .detach();
        cx.observe_keystrokes(|this, _, _, cx| {
            if this.glance.card.is_some() {
                this.close_glance(cx);
            }
        })
        .detach();
        cx.on_focus_lost(window, |this, window, cx| {
            this.sync_after_change(window, cx);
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
            this.install_at_quit();
            async {}
        })
        .detach();

        let nav = Nav::new(cx.focus_handle());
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
            update_job: Default::default(),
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
        this.check_updates(window, cx);
        let weak = cx.weak_entity();
        this.help.key_tap = Some(cx.intercept_keystrokes(move |event, window, cx| {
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
        if let Some(root) = vault.clone().filter(|_| std::env::args().any(|arg| arg == "--capture")) {
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(560.), px(96.)), cx))),
                    titlebar: None,
                    app_id: Some("io.github.thinkwithstacks.Stacks".into()),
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
                app_id: Some("io.github.thinkwithstacks.Stacks".into()),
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

fn show<V: 'static>(opened: Task<gpui::Result<WindowHandle<V>>>, cx: &mut App) {
    cx.spawn(async move |cx| {
        opened.await.expect("the window did not open");
        cx.update(|cx| cx.activate(true));
    })
    .detach();
}

#[cfg(test)]
mod tests;
