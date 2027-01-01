use logic::dock;
use platform::config;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    Context, Entity, FocusHandle, Pixels, Point, UniformListScrollHandle, Window, actions, div, prelude::*, px,
};

use crate::{ui::theme::Theme, views::editor, views::field::Field};
use logic::lang::tr;
use logic::{dates::Date, markdown::Link};

actions!(
    nav,
    [
        ShowCalendar,
        PrevMonth,
        NextMonth,
        ShowTree,
        ShowRecent,
        ShowGraph,
        ShowTags,
        ShowLinks,
        ToggleFull,
        Prev,
        Next,
        Fold,
        Unfold,
        Open,
        Close,
        NewFolder,
        Rename,
        Duplicate,
        Trash
    ]
);
actions!(nav, [OpenAside, SetIcon, ShowFolder, CopyLink, CopyPath, CopyRelative, Reveal, MoveTo]);

pub const RAIL: f32 = 40.;
pub const ROW: f32 = 28.;
pub const INDENT: f32 = 16.;
pub const LIST_W: Pixels = px(logic::dock::LIST_W);
pub const NOTE_MIN: Pixels = px(200.);
pub const GAP: Pixels = px(10.);
pub const DIVIDER: Pixels = GAP;

pub use logic::dock::{Mode, Panel};

#[derive(Default)]
pub struct View {
    mode: Mode,
    rows: Vec<Row>,
    rows_from: u64,
    scroll: UniformListScrollHandle,
    reveal: bool,
}

pub const DETAIL_MIN: f32 = 40.;

#[derive(Default)]
pub struct Menu {
    at: Point<Pixels>,
    target: Option<PathBuf>,
    text: Option<Option<Link>>,
    commented: bool,
    block: bool,
    tab: Option<usize>,
    share: Option<usize>,
    above: bool,
    chosen: Option<usize>,
    back: Option<FocusHandle>,
}

impl Menu {
    pub fn on_entry(at: Point<Pixels>, target: Option<PathBuf>) -> Self {
        Menu { at, target, ..Default::default() }
    }

    pub fn on_tab(at: Point<Pixels>, tab: usize) -> Self {
        Menu { at, tab: Some(tab), ..Default::default() }
    }

    pub fn in_text(at: Point<Pixels>, link: Option<Link>, commented: bool) -> Self {
        Menu { at, text: Some(link), commented, ..Default::default() }
    }

    pub fn on_block(at: Point<Pixels>) -> Self {
        Menu { at, text: Some(None), block: true, ..Default::default() }
    }

    pub fn share(at: Point<Pixels>, pane: usize) -> Self {
        Menu { at, share: Some(pane), ..Default::default() }
    }

    pub fn above(self) -> Self {
        Menu { above: true, ..self }
    }

    pub fn by_keys(self) -> Self {
        Menu { chosen: Some(0), ..self }
    }

    pub fn with_back(self, back: Option<FocusHandle>) -> Self {
        Menu { back, ..self }
    }

    pub fn at(&self) -> Point<Pixels> {
        self.at
    }

    pub fn corner(&self) -> gpui::Anchor {
        if self.above { gpui::Anchor::BottomLeft } else { gpui::Anchor::TopLeft }
    }

    pub fn target(&self) -> Option<&PathBuf> {
        self.target.as_ref()
    }

    pub fn text(&self) -> Option<&Option<Link>> {
        self.text.as_ref()
    }

    pub fn commented(&self) -> bool {
        self.commented
    }

    pub fn block(&self) -> bool {
        self.block
    }

    pub fn tab(&self) -> Option<usize> {
        self.tab
    }

    pub fn share_of(&self) -> Option<usize> {
        self.share
    }

    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    pub fn choose(&mut self, entry: Option<usize>) {
        self.chosen = entry;
    }

    pub fn back(&self) -> Option<&FocusHandle> {
        self.back.as_ref()
    }
}

#[derive(Clone, Copy)]
pub enum Do {
    Share(Share),
    Open,
    OpenAside,
    NewNote,
    NewDiagram,
    NewBase,
    NewFolder,
    FromTemplate,
    Rename,
    MoveTo,
    Duplicate,
    Trash,
    CopyLink,
    CopyPath,
    CopyRelative,
    CopyBibliography,
    EditReferences,
    RefreshSource,
    FindPdf,
    CopyCitation,
    SendToTablet,
    Reveal,
    Icon,
    List,
    Cut,
    Copy,
    Paste,
    Bold,
    Italic,
    Underline,
    Strike,
    Highlight,
    Code,
    Link,
    Comment,
    Bullets,
    Numbered,
    Tasks,
    Plain,
    Table(editor::TableOp),
    Block(editor::BlockOp),
    OpenLink,
    CopyAddress,
    CloseTab,
    CloseOtherTabs,
    CloseTabsInPane,
    ReopenTab,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Share {
    MarkdownCopy,
    PlainCopy,
    MarkdownSave,
    PlainSave,
    SvgCopy,
    SvgSave,
    Png,
    TableCopy,
    TableExport,
    ImageSave,
    Pdf,
}

impl Share {
    pub fn label(self) -> &'static str {
        match self {
            Self::MarkdownCopy => tr("Copy note as Markdown", "Copier la note en Markdown"),
            Self::PlainCopy => tr("Copy note as plain text", "Copier la note en texte brut"),
            Self::MarkdownSave => tr("Save a Markdown copy…", "Enregistrer une copie Markdown…"),
            Self::Pdf => tr("Save the note as PDF…", "Enregistrer la note en PDF…"),
            Self::PlainSave => tr("Save a text copy…", "Enregistrer une copie texte…"),
            Self::SvgCopy => tr("Copy as SVG", "Copier en SVG"),
            Self::SvgSave => tr("Save an SVG copy…", "Enregistrer une copie SVG…"),
            Self::Png => tr("Export as PNG", "Exporter en PNG"),
            Self::TableCopy => tr("Copy as… (table/selection)", "Copier en… (tableau/sélection)"),
            Self::TableExport => tr("Export as… (table/selection)", "Exporter en… (tableau/sélection)"),
            Self::ImageSave => tr("Save an image copy…", "Enregistrer une copie de l’image…"),
        }
    }
}

impl Do {
    pub fn keys(self, cx: &gpui::App) -> String {
        use crate::{ui::keys::of, views::editor};
        match self {
            Do::Open => of(cx, &Open),
            Do::NewNote => of(cx, &crate::actions::NewNote),
            Do::NewDiagram => of(cx, &crate::actions::NewDiagram),
            Do::NewBase => of(cx, &crate::actions::NewBase),
            Do::NewFolder => of(cx, &NewFolder),
            Do::FromTemplate => of(cx, &crate::actions::NewFromTemplate),
            Do::CopyBibliography => of(cx, &crate::actions::CopyBibliography),
            Do::EditReferences => of(cx, &crate::actions::BatchEdit),
            Do::RefreshSource => of(cx, &crate::actions::RefreshReference),
            Do::FindPdf => of(cx, &crate::actions::FindPdf),
            Do::CopyCitation => of(cx, &crate::actions::CopyCitation),
            Do::SendToTablet => of(cx, &crate::actions::SendToTablet),
            Do::Rename => of(cx, &Rename),
            Do::Duplicate => of(cx, &Duplicate),
            Do::Trash => of(cx, &Trash),
            Do::CloseTab => of(cx, &crate::actions::ClosePane),
            Do::CloseOtherTabs => of(cx, &crate::actions::CloseOtherTabs),
            Do::CloseTabsInPane => of(cx, &crate::actions::CloseTabsInPane),
            Do::ReopenTab => of(cx, &crate::actions::ReopenTab),
            Do::Cut => of(cx, &editor::Cut),
            Do::Copy => of(cx, &editor::Copy),
            Do::Paste => of(cx, &editor::Paste),
            Do::Bold => of(cx, &editor::Bold),
            Do::Italic => of(cx, &editor::Italic),
            Do::Underline => of(cx, &editor::Underline),
            Do::Strike => of(cx, &editor::Strike),
            Do::Highlight => of(cx, &editor::Highlight),
            Do::Code => of(cx, &editor::InlineCode),
            Do::Link => of(cx, &editor::InsertLink),
            Do::Comment => of(cx, &editor::Comment),
            Do::Bullets => of(cx, &editor::ListBullet),
            Do::Numbered => of(cx, &editor::ListOrdered),
            Do::Tasks => of(cx, &editor::ListTask),
            Do::Plain => of(cx, &editor::ListText),
            Do::Table(op) => of(cx, op.action().as_ref()),
            Do::Block(op) => of(cx, op.action().as_ref()),
            Do::OpenLink => format!("{}+{}", crate::ui::keys::MOD, tr("click", "clic")),
            _ => String::new(),
        }
    }
}

#[derive(Clone)]
pub struct Dragged {
    pub paths: Vec<PathBuf>,
    pub name: String,
    pub theme: Theme,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .px_2()
            .py_1()
            .rounded(t.small())
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .text_size(t.font_body())
            .text_color(t.text)
            .child(self.name.clone())
    }
}

pub struct Nav {
    focus: FocusHandle,
    mode: Mode,
    panel: Panel,
    list_w: Pixels,
    graph_w: Pixels,
    dragging: bool,
    sel: Option<PathBuf>,
    sel_row: usize,
    marked: HashSet<PathBuf>,
    followed: Option<PathBuf>,
    sel_at: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<Pixels>>>>,
    anchor: Option<PathBuf>,
    day: Date,
    open: HashSet<PathBuf>,
    rows: Vec<Row>,
    rows_from: u64,
    scroll: UniformListScrollHandle,
    reveal: bool,
    unfolded: Option<(PathBuf, std::time::Instant, u32)>,
    native_bar: bool,
    left: Pixels,
    total: Pixels,
    aside: Pixels,
    parked: HashMap<Mode, View>,
    left_shown: Vec<Mode>,
    right: Vec<Mode>,
    right_shown: Vec<Mode>,
    right_w: Pixels,
    right_dragging: bool,
    folded: HashSet<Mode>,
    window: Option<(f32, f32)>,
}

impl Nav {
    pub fn new(focus: FocusHandle) -> Self {
        Self::from_line(focus, &config::load(config::File::Layout))
    }

    pub fn restore(&mut self, line: &str) {
        let (native_bar, window) = (self.native_bar, self.window);
        *self = Self::from_line(self.focus.clone(), line);
        (self.native_bar, self.window) = (native_bar, window);
        self.save();
    }

    fn from_line(focus: FocusHandle, line: &str) -> Self {
        let saved = dock::parse(line);
        Self {
            focus,
            mode: saved.mode,
            parked: HashMap::new(),
            left_shown: saved.left_shown,
            right_w: px(saved.right_w),
            right: saved.right,
            right_shown: saved.right_shown,
            right_dragging: false,
            folded: saved.folded,
            window: saved.window,
            panel: saved.panel,
            list_w: px(saved.list_w),
            graph_w: px(saved.graph_w),
            dragging: false,
            sel: None,
            sel_row: 0,
            followed: None,
            marked: HashSet::new(),
            sel_at: Default::default(),
            anchor: None,
            day: platform::clock::today(),
            open: HashSet::new(),
            rows: Vec::new(),
            rows_from: 0,
            scroll: UniformListScrollHandle::new(),
            reveal: false,
            unfolded: None,
            native_bar: false,
            left: px(0.),
            total: px(0.),
            aside: px(0.),
        }
    }

    pub fn save(&self) {
        config::keep(config::File::Layout, &format!("{}\n", dock::write(&self.layout())));
    }

    pub fn keep_window(&mut self, size: (f32, f32)) {
        self.window = Some(size);
        self.save();
    }

    pub fn line(&self) -> String {
        dock::write(&dock::Layout { window: None, ..self.layout() })
    }

    fn layout(&self) -> dock::Layout {
        dock::Layout {
            mode: self.left_mode(),
            panel: self.panel,
            list_w: f32::from(self.list_w),
            graph_w: f32::from(self.graph_w),
            left_shown: self.left_shown.clone(),
            right: self.right.clone(),
            right_shown: self.right_shown.clone(),
            right_w: f32::from(self.right_w),
            folded: self.folded.clone(),
            window: self.window,
        }
    }

    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn panel(&self) -> Panel {
        self.panel
    }

    pub fn set_panel(&mut self, panel: Panel) {
        self.panel = panel;
    }

    pub fn toggle_full(&mut self) {
        self.panel = if self.panel == Panel::Full { Panel::Split } else { Panel::Full };
    }

    pub fn drag_to(&mut self, x: Pixels, room: Pixels) {
        self.panel = if x < px(100.) {
            Panel::Rail
        } else if x > room - px(140.) {
            Panel::Full
        } else {
            *self.width() = x;
            Panel::Split
        };
    }

    pub fn list_w(&self) -> Pixels {
        self.list_w
    }

    #[cfg(test)]
    pub fn set_list_w(&mut self, w: Pixels) {
        self.list_w = w;
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    pub fn set_dragging(&mut self, on: bool) {
        self.dragging = on;
    }

    pub fn right_dragging(&self) -> bool {
        self.right_dragging
    }

    pub fn set_right_dragging(&mut self, on: bool) {
        self.right_dragging = on;
    }

    pub fn graph_w(&self) -> Pixels {
        self.graph_w
    }

    pub fn right_w(&self) -> Pixels {
        self.right_w
    }

    pub fn set_right_w(&mut self, w: Pixels) {
        self.right_w = w;
    }

    pub fn stop_dragging(&mut self) {
        (self.dragging, self.right_dragging) = (false, false);
    }

    #[cfg(test)]
    pub fn left_shown(&self) -> &Vec<Mode> {
        &self.left_shown
    }

    #[cfg(test)]
    pub fn right_shown(&self) -> &Vec<Mode> {
        &self.right_shown
    }

    pub fn right(&self) -> &Vec<Mode> {
        &self.right
    }

    pub fn folded(&self) -> &HashSet<Mode> {
        &self.folded
    }

    pub fn sel(&self) -> &Option<PathBuf> {
        &self.sel
    }

    pub fn set_sel(&mut self, sel: Option<PathBuf>) {
        self.sel = sel;
    }

    pub fn sel_row(&self) -> usize {
        self.sel_row
    }

    pub fn set_sel_row(&mut self, row: usize) {
        self.sel_row = row;
    }

    pub fn marked(&self) -> &HashSet<PathBuf> {
        &self.marked
    }

    pub fn clear_marked(&mut self) {
        self.marked.clear();
    }

    pub fn mark(&mut self, ix: usize, extend: bool) {
        let Some(path) = self.rows.get(ix).map(|r| r.path.clone()) else {
            return;
        };
        if extend {
            let from = self.sel.as_ref().and_then(|sel| self.rows.iter().position(|r| r.path == *sel)).unwrap_or(ix);
            self.marked = self.rows[from.min(ix)..=from.max(ix)].iter().map(|r| r.path.clone()).collect();
            self.sel.get_or_insert(path);
        } else {
            if self.marked.is_empty() {
                self.marked.extend(self.sel.take());
            }
            if !self.marked.remove(&path) {
                self.marked.insert(path.clone());
            }
            let other = self.rows.iter().map(|r| &r.path).find(|p| self.marked.contains(*p)).cloned();
            self.sel = if self.marked.contains(&path) { Some(path) } else { other.or(Some(path)) };
        }
    }

    pub fn followed(&self) -> &Option<PathBuf> {
        &self.followed
    }

    pub fn set_followed(&mut self, followed: Option<PathBuf>) {
        self.followed = followed;
    }

    pub fn sel_at(&self) -> &std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<Pixels>>>> {
        &self.sel_at
    }

    pub fn anchor(&self) -> &Option<PathBuf> {
        &self.anchor
    }

    pub fn set_anchor(&mut self, anchor: Option<PathBuf>) {
        self.anchor = anchor;
    }

    pub fn day(&self) -> Date {
        self.day
    }

    pub fn set_day(&mut self, day: Date) {
        self.day = day;
    }

    pub fn open(&self) -> &HashSet<PathBuf> {
        &self.open
    }

    pub fn set_open(&mut self, open: HashSet<PathBuf>) {
        self.open = open;
    }

    pub fn open_dir(&mut self, dir: PathBuf) {
        self.open.insert(dir);
    }

    pub fn close_dir(&mut self, dir: &Path) -> bool {
        self.open.remove(dir)
    }

    pub fn close_all_dirs(&mut self) {
        self.open.clear();
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn rows_from(&self) -> u64 {
        self.rows_from
    }

    pub fn set_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
    }

    pub fn set_rows_from(&mut self, from: u64) {
        self.rows_from = from;
    }

    pub fn scroll(&self) -> &UniformListScrollHandle {
        &self.scroll
    }

    pub fn rows_of(&self, mode: Mode) -> &[Row] {
        match mode == self.mode {
            true => &self.rows,
            false => self.parked.get(&mode).map_or(&[], |view| &view.rows),
        }
    }

    pub fn scroll_of(&self, mode: Mode) -> Option<&UniformListScrollHandle> {
        match mode == self.mode {
            true => Some(&self.scroll),
            false => self.parked.get(&mode).map(|view| &view.scroll),
        }
    }

    pub fn set_needs_reveal(&mut self, on: bool) {
        self.reveal = on;
    }

    pub fn take_reveal(&mut self) -> bool {
        std::mem::take(&mut self.reveal)
    }

    pub fn native_bar(&self) -> bool {
        self.native_bar
    }

    pub fn set_native_bar(&mut self, on: bool) {
        self.native_bar = on;
    }

    pub fn left(&self) -> Pixels {
        self.left
    }

    pub fn total(&self) -> Pixels {
        self.total
    }

    pub fn set_frame(&mut self, left: Pixels, total: Pixels) {
        (self.left, self.total) = (left, total);
    }

    pub fn aside(&self) -> Pixels {
        self.aside
    }

    pub fn set_aside(&mut self, aside: Pixels) {
        self.aside = aside;
    }

    pub fn give_note_room(&mut self) {
        if self.panel == Panel::Full {
            self.panel = Panel::Split;
        }
    }

    pub fn dock_tools(&self, right: bool, tabs: &[Mode]) -> Vec<Mode> {
        let shown = if right { &self.right_shown } else { &self.left_shown };
        shown.iter().copied().filter(|m| self.right.contains(m) == right && !tabs.contains(m)).collect()
    }

    pub fn left_open(&self, tabs: &[Mode]) -> bool {
        self.panel != Panel::Rail && !self.dock_tools(false, tabs).is_empty()
    }

    pub fn right_open(&self, tabs: &[Mode]) -> bool {
        self.panel != Panel::Full && !self.dock_tools(true, tabs).is_empty()
    }

    pub fn docked(&self, mode: Mode, tabs: &[Mode]) -> bool {
        self.left_open(tabs) && self.dock_tools(false, tabs).contains(&mode)
            || self.right_open(tabs) && self.dock_tools(true, tabs).contains(&mode)
    }

    pub fn put_tool(&mut self, mode: Mode, tabs: &[Mode]) {
        let right = self.right.contains(&mode);
        if !self.docked(mode, tabs) {
            match right {
                true => self.right_shown = vec![mode],
                false => self.left_shown = vec![mode],
            }
        }
        if !right && self.panel == Panel::Rail {
            self.panel = Panel::Split;
        }
        self.folded.remove(&mode);
        self.activate(mode);
    }

    pub fn stack_tool(&mut self, mode: Mode, tabs: &[Mode]) {
        let right = self.right.contains(&mode);
        let fresh = !right && !self.left_open(tabs);
        let stack = if right { &mut self.right_shown } else { &mut self.left_shown };
        if fresh {
            stack.clear();
        }
        stack.retain(|m| *m != mode);
        stack.push(mode);
        if !right && self.panel == Panel::Rail {
            self.panel = Panel::Split;
        }
        self.folded.remove(&mode);
        self.activate(mode);
        self.reveal = true;
    }

    pub fn hide_tool(&mut self, mode: Mode, tabs: &[Mode]) {
        match self.right.contains(&mode) {
            true => self.right_shown.retain(|m| *m != mode),
            false if self.dock_tools(false, tabs) == [mode] => self.panel = Panel::Rail,
            false => self.left_shown.retain(|m| *m != mode),
        }
    }

    pub fn next_docked(&self, right: bool, tabs: &[Mode]) -> Option<Mode> {
        self.dock_tools(right, tabs)
            .first()
            .or(self.dock_tools(!right, tabs).first())
            .copied()
            .filter(|m| self.docked(*m, tabs))
    }

    pub fn toggle_fold(&mut self, mode: Mode) {
        if !self.folded.remove(&mode) {
            self.folded.insert(mode);
        }
    }

    pub fn drag_right(&mut self, x: Pixels) {
        self.right_w = (self.left + self.total - x).max(px(160.));
    }

    pub fn place_tool(&mut self, mode: Mode, right: bool, at: usize, tabs: &[Mode]) {
        let drawn = self.dock_tools(right, tabs);
        let at = match drawn.iter().position(|m| *m == mode) {
            Some(was) if was < at => at - 1,
            _ => at,
        };
        let before = drawn.iter().filter(|m| **m != mode).nth(at).copied();
        let left_drawn = self.left_open(tabs);
        self.left_shown.retain(|m| *m != mode);
        self.right_shown.retain(|m| *m != mode);
        self.right.retain(|m| *m != mode);
        let stack = match right {
            true => {
                self.right.push(mode);
                &mut self.right_shown
            }
            false => {
                if !left_drawn {
                    self.left_shown.clear();
                }
                &mut self.left_shown
            }
        };
        let at = before.and_then(|b| stack.iter().position(|m| *m == b)).unwrap_or(stack.len());
        stack.insert(at, mode);
        match (right, self.dock_tools(false, tabs).is_empty()) {
            (false, _) => {
                if self.panel != Panel::Full {
                    self.panel = Panel::Split;
                }
            }
            (true, true) => match Mode::ALL.into_iter().find(|m| !self.right.contains(m) && !tabs.contains(m)) {
                Some(other) => self.left_shown = vec![other],
                None => self.panel = Panel::Rail,
            },
            (true, false) => {}
        }
        self.folded.remove(&mode);
        self.activate(mode);
        self.reveal = true;
    }

    pub fn activate(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        let mut view = self.parked.remove(&mode).unwrap_or_else(|| View { mode, ..View::default() });
        std::mem::swap(&mut self.mode, &mut view.mode);
        std::mem::swap(&mut self.rows, &mut view.rows);
        std::mem::swap(&mut self.rows_from, &mut view.rows_from);
        std::mem::swap(&mut self.scroll, &mut view.scroll);
        std::mem::swap(&mut self.reveal, &mut view.reveal);
        self.parked.insert(view.mode, view);
    }

    #[cfg(test)]
    pub fn show_alone(&mut self, mode: Mode) {
        self.activate(mode);
        self.left_shown = vec![mode];
    }

    fn left_mode(&self) -> Mode {
        self.left_shown.first().copied().unwrap_or(self.mode)
    }

    pub fn width_mode(&self) -> Mode {
        match self.left_shown.as_slice() {
            [only] => *only,
            _ => Mode::Tree,
        }
    }

    pub fn reveal(&mut self, path: &Path) {
        self.sel = Some(path.to_path_buf());
        self.open.extend(path.ancestors().skip(1).map(Path::to_path_buf));
        self.reveal = true;
    }

    pub fn width(&mut self) -> &mut Pixels {
        match self.width_mode() {
            Mode::Graph => &mut self.graph_w,
            _ => &mut self.list_w,
        }
    }

    pub fn target_dir(&self) -> Option<PathBuf> {
        if self.panel == Panel::Rail || self.mode != Mode::Tree {
            return None;
        }
        folder_of(self.sel.as_ref()?)
    }
}

impl Nav {
    pub fn unfold(&mut self, dir: PathBuf) {
        let seq = self.unfolded.as_ref().map_or(0, |u| u.2.wrapping_add(1));
        self.unfolded = Some((dir.clone(), std::time::Instant::now(), seq));
        self.open.insert(dir);
    }

    pub fn fading(&self, path: &Path) -> Option<u32> {
        let (dir, at, seq) = self.unfolded.as_ref()?;
        (at.elapsed() < crate::ui::widgets::FADE && path.starts_with(dir) && path != dir).then_some(*seq)
    }
}

pub fn folder_of(sel: &Path) -> Option<PathBuf> {
    if sel.is_dir() { Some(sel.to_path_buf()) } else { sel.parent().map(Path::to_path_buf) }
}

pub type Listed = (Vec<String>, Vec<(PathBuf, Vec<String>)>);

type Made = (String, [u64; 3], Rc<Listed>);

pub struct Listing {
    of: PathBuf,
    by: usize,
    back: bool,
    filter: Entity<Field>,
    edit: Option<(PathBuf, String, Entity<Field>)>,
    scroll: gpui::ScrollHandle,
    listed: RefCell<Option<Made>>,
}

impl Listing {
    pub fn new(of: PathBuf, filter: Entity<Field>) -> Self {
        Self {
            of,
            by: 0,
            back: false,
            filter,
            edit: None,
            scroll: gpui::ScrollHandle::new(),
            listed: Default::default(),
        }
    }

    pub fn of(&self) -> &Path {
        &self.of
    }

    pub fn by(&self) -> usize {
        self.by
    }

    pub fn reversed(&self) -> bool {
        self.back
    }

    pub fn filter(&self) -> &Entity<Field> {
        &self.filter
    }

    pub fn edit(&self) -> Option<&(PathBuf, String, Entity<Field>)> {
        self.edit.as_ref()
    }

    pub fn scroll(&self) -> &gpui::ScrollHandle {
        &self.scroll
    }

    pub fn sort_by(&mut self, col: usize) {
        (self.back, self.by) = (self.by == col && !self.back, col);
        self.listed.take();
    }

    pub fn listed(&self, filter: &str, state: [u64; 3], make: impl FnOnce() -> Listed) -> Rc<Listed> {
        if let Some((words, of, listed)) = &*self.listed.borrow()
            && (words.as_str(), *of) == (filter, state)
        {
            return listed.clone();
        }
        let listed = Rc::new(make());
        *self.listed.borrow_mut() = Some((filter.to_string(), state, listed.clone()));
        listed
    }

    pub fn set_edit(&mut self, cell: Option<(PathBuf, String, Entity<Field>)>) {
        self.edit = cell;
    }
}

pub use logic::rows::{ellipsize, share};
pub use logic::tree::{Row, tag_of, tag_rows, tree_rows};

#[cfg(test)]
mod tests {
    use super::*;
    use logic::rows::split_ext;
    use platform::scratch::TempDir;
    use std::fs;

    #[test]
    fn a_row_splits_its_extension_off_a_file_name_only() {
        let row = |file: &str, name: &str, dir| Row { path: PathBuf::from(file), name: name.into(), depth: 0, dir };
        assert_eq!(row("n.v2.md", "n.v2", None).split(), ("n.v2", ""));
        assert_eq!(row("Dossier.v2", "Dossier.v2", Some(false)).split(), ("Dossier.v2", ""));
        assert_eq!(row("t/a.csv", "a.csv", None).split(), ("a", ".csv"));
        let width = |t: &str| t.chars().count() as f32;
        let (stem, ext) = split_ext("Très longue note de réunion.pdf");
        let cut = ellipsize(stem, 16. - width(ext), width);
        assert_eq!(format!("{cut}{ext}"), "Très longue….pdf");
        assert!(width(&format!("{cut}{ext}")) <= 16.);
    }

    #[test]
    fn every_kind_of_row_has_its_icon() {
        let row = |file: &str, dir: Option<bool>| Row { path: PathBuf::from(file), name: String::new(), depth: 0, dir };
        assert_eq!(row("a/Dossier.v2", Some(false)).icon(), "folder.svg");
        assert_eq!(row("a/Dossier.v2", Some(true)).icon(), "folder-open.svg");
        for (file, icon) in [
            ("note.md", "note.svg"),
            ("NOTE.MD", "note.svg"),
            ("table.CSV", "table.svg"),
            ("t.tsv", "table.svg"),
            ("Livres.base", "table.svg"),
            ("schéma.svg", "diagram.svg"),
            ("photo.PNG", "image.svg"),
            ("p.jpg", "image.svg"),
            ("doc.pdf", "file.svg"),
            ("sans extension", "file.svg"),
        ] {
            assert_eq!(row(file, None).icon(), icon, "{file}");
        }
    }

    #[test]
    fn a_file_selected_in_the_tree_is_not_a_folder() {
        let root = TempDir::new("nav");
        fs::create_dir_all(root.join("Dossier.v2")).unwrap();
        for file in ["note.md", "schéma.svg", "photo.png", "table.csv", "sans extension", "Dossier.v2/dedans.md"] {
            fs::write(root.join(file), "").unwrap();
        }
        assert_eq!(folder_of(&root.join("Dossier.v2")), Some(root.join("Dossier.v2")));
        assert_eq!(folder_of(&root), Some(root.clone()));
        for file in ["note.md", "schéma.svg", "photo.png", "table.csv", "sans extension"] {
            assert_eq!(folder_of(&root.join(file)), Some(root.clone()), "{file}");
        }
        assert_eq!(folder_of(&root.join("Dossier.v2/dedans.md")), Some(root.join("Dossier.v2")));
        assert_eq!(folder_of(&root.join("disparu.svg")), Some(root.clone()));
        assert_eq!(folder_of(Path::new("/")), Some(PathBuf::from("/")));
    }
}
