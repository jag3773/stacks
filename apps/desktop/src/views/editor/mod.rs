mod aim;
mod blocks;
mod citing;
mod clipboard;
mod completion;
mod cursor;
mod edit;
mod embed;
mod extract;
mod find;
mod format_bar;
mod formulas;
mod frame;
mod front;
mod front_edit;
pub mod grid;
mod input;
mod layout;
mod linking;
mod links;
mod mouse;
mod notes;
mod paint;
mod render;
mod rows;
mod shaped;
mod style;
mod table;
mod vim;

use grid::TableRow;

pub use aim::*;
pub use blocks::*;
pub use citing::{Citable, Cited};
use completion::*;
use cursor::*;
use edit::*;
use embed::*;
use find::*;
pub use format_bar::*;
use formulas::*;
use layout::*;
use mouse::*;
pub use notes::*;
use paint::*;
pub use rows::*;
pub use shaped::*;
pub use table::*;

use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    fs,
    hash::{BuildHasherDefault, Hash, Hasher},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, BorderStyle, Bounds, ClipboardEntry, ClipboardItem, ContentMask, Context, Corners, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, FontStyle, FontWeight,
    GlobalElementId, Hitbox, HitboxBehavior, Hsla, Image, ImageFormat, ImgResourceLoader, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderImage, Resource, ScrollEvent,
    SharedString, Size, StrikethroughStyle, Style, TextAlign, TextRun, TransformationMatrix, UTF16Selection,
    UnderlineStyle, Window, WrappedLine, actions, div, fill, font, point, prelude::*, px, quad, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

pub use front::Place;
#[cfg(test)]
pub use front::Shown;
pub use vim::VimKeys;

use crate::{ui::theme::Theme, ui::theme::Wide, views::graph, views::viewer::Source};
use logic::block;
use logic::diagram::Diagram;
use logic::lang::tr;
use logic::markdown::{self as md, Enter, Kind, Link, ListStyle};
use platform::figure;
use platform::svg;
use store::vault;

actions!(
    editor,
    [
        AlignLeft,
        AlignCenter,
        AlignRight,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToStart,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        Home,
        End,
        DocStart,
        DocEnd,
        PageUp,
        PageDown,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        SelectDocStart,
        SelectDocEnd,
        SelectAll,
        Newline,
        Indent,
        Outdent,
        ToggleTask,
        ListBullet,
        ListOrdered,
        ListTask,
        ListText,
        ListCycle,
        TableRowAbove,
        TableRowBelow,
        TableColLeft,
        TableColRight,
        TableDuplicateRow,
        TableDuplicateCol,
        TableMoveRowUp,
        TableMoveRowDown,
        TableMoveColLeft,
        TableMoveColRight,
        TableDeleteRow,
        TableDeleteCol,
        TableDeleteSpan,
        TableDelete,
        TableSortAsc,
        TableSortDesc,
        TableTranspose,
        TableAutoSum,
        TableCopyResults,
        OpenEmbed,
        BlockText,
        BlockHeading1,
        BlockHeading2,
        BlockHeading3,
        BlockBullet,
        BlockOrdered,
        BlockTask,
        BlockQuote,
        BlockCode,
        BlockDuplicate,
        BlockUp,
        BlockDown,
        BlockDelete,
        Bold,
        Italic,
        Underline,
        Strike,
        Highlight,
        InlineCode,
        SelectNext,
        InsertLink,
        Comment,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        Cancel,
        Find,
        FindReplace,
        FindNext,
        FindPrev,
        FindEnter,
        FindSwitch,
        FindCase,
        FindWord,
        FindRegex,
        ReplaceInVault,
        ReplaceAll,
    ]
);

pub(super) const FOOTER: Pixels = px(56.);
const TOP: Pixels = px(20.);
pub const MAX_WIDTH: Pixels = px(720.);
const SIDE: Pixels = px(24.);

const COPY_SIZE: Pixels = px(22.);
const MATH_SCALE: f32 = 1.2;
const IMAGE_GAP: Pixels = px(8.);
const BLOCK_ROOM: Pixels = px(9.);
const BROKEN: Pixels = px(20.);
fn in_code_at(content: &str, line_start: usize) -> bool {
    content[..line_start].lines().filter(|l| md::is_fence(l)).count() % 2 == 1
        && content[line_start..].lines().any(md::is_fence)
}

#[cfg(test)]
pub static MEASURING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Default)]
pub struct VaultLookups {
    pub notes: Vec<String>,
    pub images: HashMap<String, PathBuf>,
    pub sources: HashMap<String, PathBuf>,
    pub habits: Rc<logic::obsidian::Habits>,
}

impl VaultLookups {
    pub fn new(
        notes: Vec<String>,
        images: &[PathBuf],
        sources: HashMap<String, PathBuf>,
        habits: Rc<logic::obsidian::Habits>,
    ) -> Self {
        let images = images.iter().map(|p| (graph::image_name(p).to_lowercase(), p.clone())).collect();
        Self { notes, images, sources, habits }
    }
}

pub fn find_picture(dirs: &[PathBuf], images: &HashMap<String, PathBuf>, path: &str) -> Option<PathBuf> {
    let root = dirs.last();
    let found = dirs.iter().map(|d| d.join(path)).find(|p| p.is_file() && root.is_some_and(|r| inside(r, p)));
    found.or_else(|| images.get(&path.rsplit('/').next()?.to_lowercase()).cloned())
}

fn inside(root: &Path, file: &Path) -> bool {
    let (Ok(root), Ok(file)) = (fs::canonicalize(root), fs::canonicalize(file)) else {
        return false;
    };
    file.starts_with(root)
}

pub enum EditorEvent {
    Changed,
    Open(Link),
    OpenAside(Link),
    Swap(logic::search::Swap),
    Menu(Point<Pixels>, Option<Link>, bool, bool),
    BlockMenu(Point<Pixels>),
    Aim(Option<Aimed>),
    View(Source),
    OpenAt(logic::embed::Target, bool),
    Failed(String),
    Hint(&'static str),
    PasteFiles(Vec<PathBuf>, usize),
    Locate(Citable),
    Ex { save: bool, close: bool },
}

type CountKey = (u64, Option<Range<usize>>);

#[derive(Clone, Copy, PartialEq)]
pub struct Chrome {
    pub bar_here: bool,
}

impl Default for Chrome {
    fn default() -> Self {
        Chrome { bar_here: true }
    }
}

pub struct Editor {
    focus: FocusHandle,
    content: String,
    sel: Range<usize>,
    reversed: bool,
    more: Vec<(Range<usize>, bool)>,
    held: bool,
    marked: Option<Range<usize>>,
    selecting: bool,
    anchor: Option<(Range<usize>, bool)>,
    goal_x: Option<Pixels>,
    undo: Snapshots,
    redo: Snapshots,
    last_edit: Option<Instant>,
    edited_at: usize,
    vault: Rc<VaultLookups>,
    dirs: Vec<PathBuf>,
    copied: Option<usize>,
    hover: Option<usize>,
    view_hover: Option<usize>,
    big_hover: Option<usize>,
    copy_hitboxes: Vec<(usize, Hitbox)>,
    view_hitboxes: Vec<(usize, Hitbox)>,
    big_hitboxes: Vec<(usize, Hitbox)>,
    figures: Figures,
    waiting: Vec<Job>,
    shaped: FastMap<u64, (Rc<Shaped>, u32)>,
    frame: u32,
    cells: grid::Cache,
    ac_index: usize,
    ac_dismissed: Option<usize>,
    typing: bool,
    cited: Option<Cited>,
    grid: Option<(usize, usize)>,
    grid_typed: String,
    grid_hitbox: Option<Hitbox>,
    tables: Vec<(Range<usize>, Bounds<Pixels>)>,
    table_hitboxes: Vec<Hitbox>,
    table_hover: Option<(usize, Option<usize>)>,
    geos: Vec<Geo>,
    marks: Option<Marks>,
    reason: Option<Rc<str>>,
    readonly: bool,
    aimed: Option<usize>,
    embeds: Embeds,
    part_hover: Option<(usize, Part)>,
    pointer: Point<Pixels>,
    hand: Option<CursorStyle>,
    view_hitbox: Option<Hitbox>,
    blocks: Option<(u64, Rc<Vec<Range<usize>>>)>,
    handles: BlockHandles,
    drop_mark: Option<usize>,
    pick: Option<Pick>,
    moving: Option<Moving>,
    table_x: HashMap<usize, Pixels>,
    thumbs: Vec<Bounds<Pixels>>,
    theme: Theme,
    rows: Vec<Row>,
    version: u64,
    revision: u64,
    rows_revision: u64,
    counted: Option<(CountKey, String)>,
    tally: Option<(u64, String, (usize, usize))>,
    chrome: Chrome,
    bar: BarState,
    front: front::Front,
    top: Pixels,
    epoch: u64,
    dmg: Option<Damage>,
    laid: Option<Laid>,
    force_full: bool,
    #[cfg(test)]
    compare: bool,
    #[cfg(test)]
    counts: (usize, usize, usize),
    laid_out: Option<LayoutKey>,
    pictures: u64,
    loading: bool,
    total_y: Pixels,
    opening: Vec<usize>,
    table_meta: Vec<TableMeta>,
    big: Vec<BigBlock>,
    big_style: u64,
    origin: Point<Pixels>,
    width: Pixels,
    room: Pixels,
    viewport: Bounds<Pixels>,
    scroll_y: Pixels,
    reveal: bool,
    reveal_top: bool,
    find: Option<Finder>,
    found: Option<Finder>,
    vim: Option<Box<vim::Vim>>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Editor {
    #[cfg(test)]
    pub fn chrome(&self) -> Chrome {
        self.chrome
    }

    pub fn set_chrome(&mut self, chrome: Chrome) {
        if self.chrome != chrome {
            self.chrome = chrome;
        }
    }

    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            content: String::new(),
            sel: 0..0,
            reversed: false,
            more: Vec::new(),
            held: false,
            marked: None,
            selecting: false,
            anchor: None,
            goal_x: None,
            undo: Snapshots::default(),
            redo: Snapshots::default(),
            last_edit: None,
            edited_at: usize::MAX,
            vault: Rc::default(),
            dirs: Vec::new(),
            copied: None,
            hover: None,
            view_hover: None,
            big_hover: None,
            copy_hitboxes: Vec::new(),
            view_hitboxes: Vec::new(),
            big_hitboxes: Vec::new(),
            figures: FastMap::default(),
            waiting: Vec::new(),
            shaped: FastMap::default(),
            frame: 0,
            cells: grid::Cache::default(),
            ac_index: 0,
            ac_dismissed: None,
            typing: false,
            cited: None,
            grid: None,
            grid_typed: String::new(),
            grid_hitbox: None,
            tables: Vec::new(),
            table_hitboxes: Vec::new(),
            table_hover: None,
            geos: Vec::new(),
            marks: None,
            reason: None,
            readonly: false,
            aimed: None,
            embeds: Embeds::default(),
            part_hover: None,
            pointer: Point::default(),
            hand: None,
            view_hitbox: None,
            blocks: None,
            handles: BlockHandles::default(),
            drop_mark: None,
            pick: None,
            moving: None,
            table_x: HashMap::new(),
            thumbs: Vec::new(),
            theme,
            rows: Vec::new(),
            version: 0,
            revision: 0,
            rows_revision: 0,
            counted: None,
            tally: None,
            chrome: Chrome::default(),
            bar: BarState::default(),
            front: front::Front::default(),
            top: TOP,
            epoch: 0,
            dmg: None,
            laid: None,
            force_full: false,
            #[cfg(test)]
            compare: !MEASURING.load(std::sync::atomic::Ordering::Relaxed),
            #[cfg(test)]
            counts: (0, 0, 0),
            laid_out: None,
            pictures: 0,
            loading: false,
            total_y: px(0.),
            opening: Vec::new(),
            table_meta: Vec::new(),
            big: Vec::new(),
            big_style: 0,
            origin: Point::default(),
            width: MAX_WIDTH,
            room: MAX_WIDTH,
            viewport: Bounds::default(),
            scroll_y: px(0.),
            reveal: false,
            reveal_top: false,
            find: None,
            found: None,
            vim: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn load(&mut self, text: String, cursor: usize, cx: &mut Context<Self>) {
        let cursor = cursor.min(text.len());
        self.version += 1;
        self.revision += 1;
        self.epoch += 1;
        self.content = text;
        self.sel = cursor..cursor;
        self.reversed = false;
        self.more.clear();
        self.marked = None;
        self.undo = Snapshots::default();
        self.redo = Snapshots::default();
        self.last_edit = None;
        self.typing = false;
        self.edited_at = usize::MAX;
        self.scroll_y = px(0.);
        self.table_x.clear();
        self.selecting = false;
        self.front.load();
        self.vim_loaded(false);
        self.reveal = true;
        cx.notify();
    }

    pub fn reread(&mut self, text: String, cursor: usize, cx: &mut Context<Self>) {
        let (mut undo, mut redo) = (std::mem::take(&mut self.undo), std::mem::take(&mut self.redo));
        if text != self.content {
            undo.push(self.content.clone(), self.sel.clone());
            redo = Snapshots::default();
        }
        self.load(text, cursor, cx);
        (self.undo, self.redo) = (undo, redo);
    }

    pub fn has_selection(&self) -> bool {
        !self.sel.is_empty() || self.more.iter().any(|(sel, _)| !sel.is_empty()) || self.pick_cells().is_some()
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.version += 1;
        self.epoch += 1;
        self.theme = theme;
        cx.notify();
    }

    pub fn rest(&mut self) {
        self.shaped = FastMap::default();
        self.rows = Vec::new();
        self.geos = Vec::new();
        self.figures = FastMap::default();
        self.laid = None;
        self.laid_out = None;
        self.epoch += 1;
    }

    pub fn set_vault(&mut self, vault: Rc<VaultLookups>, me: Option<String>) {
        self.vault = vault;
        self.embeds.trail = me.into_iter().map(|m| m.to_lowercase()).collect();
        self.embeds.recheck = true;
        self.version += 1;
        self.epoch += 1;
        self.laid_out = None;
    }

    pub fn lookups(&self) -> (Vec<PathBuf>, HashMap<String, PathBuf>, HashMap<String, PathBuf>) {
        (self.dirs.clone(), self.vault.images.clone(), self.vault.sources.clone())
    }

    pub fn set_dirs(&mut self, dirs: Vec<PathBuf>) {
        self.version += 1;
        self.epoch += 1;
        self.dirs = dirs;
    }

    pub fn code_at_cursor(&self) -> Option<&str> {
        md::code_block(&self.content, self.cursor()).map(|r| &self.content[r])
    }

    #[cfg(test)]
    pub fn copy_button(&self) -> Option<Point<Pixels>> {
        Some(self.copy_bounds(self.rows.iter().find(|r| r.opens)?).center())
    }

    #[cfg(test)]
    pub fn decorations(&self, prefix: &str) -> (usize, Option<(f32, f32)>) {
        let row = self.rows.iter().find(|r| self.content[r.start..].starts_with(prefix)).unwrap();
        let image = row.image.as_ref().map(|(_, s)| (s.width.into(), s.height.into()));
        (row.shaped.subs.len(), image)
    }

    #[cfg(test)]
    pub fn view_button(&self, prefix: &str) -> Option<Point<Pixels>> {
        let row = self.rows.iter().find(|r| self.views(r) && self.content[r.start..].starts_with(prefix))?;
        Some(self.view_bounds(row).center())
    }

    #[cfg(test)]
    pub fn enlargeable(&self) -> Vec<(usize, Bounds<Pixels>, Bounds<Pixels>, bool)> {
        let rows = self.rows.iter();
        rows.filter_map(|r| {
            Some((r.start, self.image_bounds(r)?, self.big_bounds(r)?, self.big_hover == Some(r.start)))
        })
        .collect()
    }

    #[cfg(test)]
    pub fn figure_count(&self) -> (usize, usize) {
        (self.figures.len(), self.waiting.len())
    }

    #[cfg(test)]
    pub fn plus_buttons(&self) -> Option<[Point<Pixels>; 2]> {
        Some(plus_bars(self.tables.first()?.1).map(|bar| bar.center()))
    }

    pub fn counts(&mut self) -> String {
        let key = (self.version, (!self.sel.is_empty()).then(|| self.sel.clone()));
        if let Some((_, label)) = self.counted.as_ref().filter(|(known, _)| *known == key) {
            return label.clone();
        }
        let plural = |n: usize, one, many| format!("{n} {}", logic::lang::plural(n, one, many));
        let both = |(words, chars): (usize, usize)| {
            format!(
                "{} · {}",
                plural(words, ("word", "mot"), ("words", "mots")),
                plural(chars, ("character", "caractère"), ("characters", "caractères"))
            )
        };
        let label = if self.sel.is_empty() {
            let whole = match &self.tally {
                Some((version, _, whole)) if *version == self.version => *whole,
                Some((_, old, was)) => logic::search::recount(old, *was, &self.content),
                None => logic::search::counts(&self.content),
            };
            if self.tally.as_ref().is_none_or(|(version, ..)| *version != self.version) {
                self.tally = Some((self.version, self.content.clone(), whole));
            }
            both(whole)
        } else {
            format!(
                "{} {}",
                tr("Selection:", "Sélection :"),
                both(logic::search::counts(&self.content[self.sel.clone()]))
            )
        };
        self.counted = Some((key, label.clone()));
        label
    }

    #[cfg(test)]
    pub fn kind_at(&self, i: usize) -> Option<Kind> {
        Some(self.rows[self.row_at(i)?].kind)
    }

    #[cfg(test)]
    pub fn unreadable(&self) -> Vec<&'static str> {
        self.rows.iter().filter_map(|r| r.broken).collect()
    }

    #[cfg(test)]
    pub fn top_margin(&self) -> Pixels {
        self.top
    }

    pub fn position(&self) -> usize {
        self.cursor()
    }

    pub fn view(&self) -> (usize, f32) {
        (self.cursor(), self.scroll_y.into())
    }

    pub fn set_view(&mut self, at: usize, scroll: f32, cx: &mut Context<Self>) {
        self.more.clear();
        self.move_to(self.clamp(at), cx);
        self.scroll_y = px(scroll);
        self.reveal = false;
    }

    #[cfg(test)]
    pub fn block_lines(&self) -> Vec<(usize, bool, bool, f32, f32)> {
        let lines = self.rows.iter().filter(|r| matches!(r.kind, Kind::Code | Kind::Fence | Kind::Quote));
        lines.map(|r| (r.start, r.head, r.foot, f32::from(r.pad), f32::from(r.gap))).collect()
    }

    #[cfg(test)]
    pub fn heading_rows(&self) -> Vec<(usize, u8, f32, f32)> {
        let found = self.rows.iter().filter_map(|r| {
            if let Kind::Heading(n) = r.kind { Some((r.start, n, f32::from(r.pad), f32::from(r.lh))) } else { None }
        });
        found.collect()
    }

    #[cfg(test)]
    pub fn hidden_rows(&self) -> usize {
        self.rows.iter().filter(|r| r.hidden()).count()
    }

    #[cfg(test)]
    pub fn span(&self) -> Range<usize> {
        self.sel.clone()
    }

    #[cfg(test)]
    pub fn selected(&self) -> &str {
        &self.content[self.sel.clone()]
    }

    fn fences_before(&self, at: usize) -> usize {
        self.content[..at].lines().filter(|l| md::is_fence(l)).count()
    }

    fn in_code(&self, line_start: usize) -> bool {
        in_code_at(&self.content, line_start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform::scratch::TempDir;

    #[test]
    fn images_stay_inside_the_vault() {
        let base = TempDir::new("inside");
        let (vault, outside) = (base.join("vault"), base.join("outside.png"));
        fs::create_dir_all(vault.join("notes")).unwrap();
        fs::create_dir_all(vault.join("assets")).unwrap();
        fs::write(vault.join("assets/p.png"), "").unwrap();
        fs::write(&outside, "").unwrap();
        let notes = vault.join("notes");
        assert!(inside(&vault, &notes.join("../assets/p.png")));
        assert!(inside(&vault, &vault.join("assets/p.png")));
        assert!(!inside(&vault, &notes.join("../../outside.png")));
        assert!(!inside(&vault, &outside));
        assert!(!inside(&vault, &vault.join("absent.png")));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, vault.join("lien.png")).unwrap();
            assert!(!inside(&vault, &vault.join("lien.png")));
        }
    }

    #[test]
    fn history_returns_each_state() {
        let states = ["", "é", "éa", "éa\nligne", "a\nligne", "a\nligné"];
        let mut history = Snapshots::default();
        for (i, state) in states.iter().enumerate() {
            history.push(state.to_string(), i..i);
        }
        assert!(history.earlier.iter().all(|(_, _, own, _)| own.len() <= 2));
        for (i, state) in states.iter().enumerate().rev() {
            assert_eq!(history.pop(), Some((state.to_string(), i..i)));
        }
        assert_eq!(history.pop(), None);
    }

    #[test]
    fn tables_get_room_by_setting() {
        let (pane, text) = (px(1000.), px(720.));
        assert_eq!(table_room(Wide::Column, pane, text), text);
        assert_eq!(table_room(Wide::Centered, pane, text), px(952.));
        let narrow = px(500.);
        assert_eq!(table_room(Wide::Centered, narrow, narrow - SIDE * 2.), narrow - SIDE * 2.);
        assert_eq!(table_lead(Wide::Centered, px(952.), text), px(116.));
        assert_eq!(table_lead(Wide::Centered, px(300.), text), px(0.));
        assert_eq!(table_lead(Wide::Column, px(952.), text), px(0.));
    }
}

#[cfg(test)]
mod fence_tests {
    use super::*;

    #[test]
    fn editor_and_walk_agree_on_fences() {
        let layouts = [
            "a\n```\nb\n```\nc",
            "a\n```\nb",
            "```\nb\n```\n```\nc",
            "```\na\n```\n```\nb\n```\n```\nc\nd",
            "```\n```\ntext\n```",
            "x\n```rust\nfn a() {}\n```\ny\n```mermaid\ngraph TD\n",
            "```",
            "",
            "t\n\n```\n\n```\n\nu\n",
            "```\na\n```\n```\n```\nb",
        ];
        for text in layouts {
            let mut inside_before = false;
            for line in md::walk(text) {
                if !line.fence {
                    assert_eq!(in_code_at(text, line.at), line.code, "{text:?}, line at {}", line.at);
                } else if inside_before {
                    assert!(in_code_at(text, line.at), "closing fence of {text:?} at {}", line.at);
                }
                inside_before = line.code;
            }
        }
    }
}
