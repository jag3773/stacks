mod clipboard;
mod disk;
mod edit;
mod input;
mod mouse;
mod render;
mod widths;

pub use disk::*;
use edit::*;
use mouse::*;
pub use widths::ems;

use std::{
    cell::Cell,
    fs,
    io::BufWriter,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use gpui::{
    Action, App, Bounds, ClipboardItem, Context, ElementInputHandler, EventEmitter, FocusHandle, Focusable, FontWeight,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Stateful, Window, actions,
    canvas, div, prelude::*, px,
};

use crate::{
    ui::line::{self, Line},
    ui::theme::Theme,
    ui::widgets::{self, button, pill, tip},
    views::editor::{self, TableOp},
};
use logic::lang::{plural, tr};
use logic::markdown;
use logic::table::{self, Encoding, Format, Style, Table, WriteError};
use logic::undo::History;
use store::vault;

actions!(
    sheet,
    [
        Left,
        Right,
        Up,
        Down,
        ExtendLeft,
        ExtendRight,
        ExtendUp,
        ExtendDown,
        PageUp,
        PageDown,
        RowStart,
        RowEnd,
        Origin,
        Corner,
        FirstRow,
        LastRow,
        Next,
        Previous,
        Enter,
        Edit,
        Cancel,
        Backspace,
        Delete,
        Copy,
        Cut,
        Paste,
        SelectAll,
        SelectRow,
        SelectCol,
        Undo,
        Redo,
        InsertBelow,
        InsertAbove,
        DeleteRows,
        PickDelimiter,
        PickEncoding,
        PickHeader,
        PickCopyAs,
        PickExport,
        WidenColumn,
        NarrowColumn,
        FitColumn,
        ResetColumnWidths
    ]
);

pub fn summary(rows: usize, cols: usize) -> String {
    let (r, c) = (
        plural(rows, ("row", "ligne"), ("rows", "lignes")),
        plural(cols, ("column", "colonne"), ("columns", "colonnes")),
    );
    format!("{} {r} · {} {c}", logic::lang::number(rows), logic::lang::number(cols))
}

const ROW: f32 = 26.;
const GUTTER: f32 = 52.;
const PAD: f32 = 8.;
const SAMPLE: usize = 200;
const MIN_CHARS: usize = 4;
const MAX_CHARS: usize = 40;
const HANDLE: f32 = 4.;
const EDGE: f32 = 12.;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Delimiter,
    Encoding,
    Header,
    CopyAs,
    Export,
}

impl Pick {
    pub fn action(self) -> Box<dyn Action> {
        match self {
            Pick::Delimiter => PickDelimiter.boxed_clone(),
            Pick::Encoding => PickEncoding.boxed_clone(),
            Pick::Header => PickHeader.boxed_clone(),
            Pick::CopyAs => PickCopyAs.boxed_clone(),
            Pick::Export => PickExport.boxed_clone(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Pick::Delimiter => tr("Table delimiter…", "Délimiteur du tableau…"),
            Pick::Encoding => tr("Table encoding…", "Encodage du tableau…"),
            Pick::Header => tr("Table header row", "Ligne d'en-tête du tableau"),
            Pick::CopyAs => tr("Copy table as…", "Copier le tableau en…"),
            Pick::Export => tr("Export table…", "Exporter le tableau…"),
        }
    }
}

pub enum SheetEvent {
    Error(String),
    Said(&'static str),
    Exported,
    Kept(PathBuf),
}

pub fn delimiter_option(d: u8) -> String {
    let sign = match d {
        b'\t' => "⇥".to_string(),
        b' ' => "␣".to_string(),
        d => char::from(d).to_string(),
    };
    format!("{}  {sign}", table::delimiter_label(d))
}

pub struct Sheet {
    focus: FocusHandle,
    theme: Theme,
    path: PathBuf,
    format: Format,
    table: Table,
    stamp: Option<(SystemTime, u64)>,
    cursor: (usize, usize),
    anchor: (usize, usize),
    more: Vec<((usize, usize), (usize, usize))>,
    by_col: bool,
    edit: Option<Line>,
    edit_scroll: Rc<Cell<Pixels>>,
    widths: Vec<f32>,
    xs: Vec<f32>,
    chosen: Vec<Option<f32>>,
    mono: Vec<bool>,
    scroll: (f32, f32),
    body: Bounds<Pixels>,
    drag: Drag,
    history: History<Vec<Change>>,
    dirty: bool,
    generation: usize,
    disk: Arc<Disk>,
    lossy: bool,
    copied: bool,
    export_at: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl EventEmitter<SheetEvent> for Sheet {}

impl Focusable for Sheet {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Sheet {
    pub fn new(path: PathBuf, loaded: Loaded, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            focus: cx.focus_handle(),
            theme,
            format: loaded.format,
            table: loaded.table,
            stamp: loaded.stamp,
            cursor: (0, 0),
            anchor: (0, 0),
            more: Vec::new(),
            by_col: false,
            edit: None,
            edit_scroll: Rc::default(),
            widths: Vec::new(),
            xs: Vec::new(),
            chosen: kept(&path).widths,
            mono: Vec::new(),
            scroll: (0., 0.),
            body: Bounds::default(),
            drag: Drag::None,
            history: History::default(),
            dirty: false,
            generation: 0,
            disk: Arc::new(Disk::new(loaded.seen)),
            lossy: loaded.lossy,
            copied: false,
            export_at: Rc::default(),
            path,
        };
        this.fresh_table();
        this
    }

    pub fn export_button(&self) -> Option<Bounds<Pixels>> {
        self.export_at.get()
    }

    pub fn sync(&mut self, theme: Theme) {
        let resized = theme.size != self.theme.size;
        self.theme = theme;
        if resized {
            self.measure();
        }
    }

    pub fn toggle_header(&mut self, cx: &mut Context<Self>) {
        self.format.header = !self.format.header;
        remember_format(&self.path, Some(self.format));
        self.clamp();
        cx.notify();
    }

    fn cols(&self) -> usize {
        self.table.cols().max(1)
    }

    fn first(&self) -> usize {
        self.format.header as usize
    }

    fn text_px(&self) -> f32 {
        (self.theme.size * 0.9).round().max(11.)
    }

    fn longest(&self, cap: usize) -> Vec<f32> {
        let mut ems = vec![0f32; self.cols()];
        for r in 0..self.table.rows().min(SAMPLE) {
            for (c, field) in self.table.row(r).iter().enumerate() {
                ems[c] = ems[c].max(widths::ems(field, self.mono.get(c).copied().unwrap_or(false), cap));
            }
        }
        ems
    }

    fn measure(&mut self) {
        self.mono = self.table.code_columns(self.first(), SAMPLE);
        self.chosen.resize(self.cols(), None);
        let px = self.text_px();
        self.widths = self
            .longest(MAX_CHARS + 1)
            .iter()
            .zip(&self.chosen)
            .map(|(&em, chosen)| match chosen {
                Some(chars) => widths::to_px(*chars, px, PAD),
                None => em.clamp(MIN_CHARS as f32 * 0.6, MAX_CHARS as f32 * 0.6) * px + 2. * PAD,
            })
            .collect();
        self.place();
    }

    fn set_width(&mut self, col: usize, px: f32, keep: bool) {
        if col >= self.widths.len() {
            return;
        }
        let chars = widths::to_chars(px, self.text_px(), PAD);
        self.chosen.resize(self.cols(), None);
        self.chosen[col] = Some(chars);
        self.widths[col] = widths::to_px(chars, self.text_px(), PAD);
        self.place();
        self.clamp();
        if keep {
            self.keep_widths();
        }
    }

    fn keep_widths(&self) {
        remember_widths(&self.path, &self.chosen);
    }

    fn picked_cols(&self) -> Vec<usize> {
        let all: std::collections::BTreeSet<usize> = self.selections().into_iter().flat_map(|(_, cols)| cols).collect();
        all.into_iter().filter(|&c| c < self.widths.len()).collect()
    }

    fn step_width(&mut self, step: f32, cx: &mut Context<Self>) {
        self.finish(cx);
        let char_px = widths::to_px(1., self.text_px(), 0.);
        for c in self.picked_cols() {
            self.set_width(c, self.widths[c] + step * char_px, false);
        }
        self.keep_widths();
        cx.notify();
    }

    fn fit_cols(&mut self, cols: &[usize]) {
        let (px, view) = (self.text_px(), self.view().0);
        let cap = if view > 0. { (view / (px * 0.5)) as usize + 1 } else { 10_000 };
        let longest = self.longest(cap);
        for &c in cols {
            let chars = widths::fit(longest[c], view, px, PAD);
            self.set_width(c, widths::to_px(chars, px, PAD), false);
        }
        self.keep_widths();
    }

    fn fit_selection(&mut self, cx: &mut Context<Self>) {
        self.finish(cx);
        self.fit_cols(&self.picked_cols());
        cx.notify();
    }

    fn reset_widths(&mut self, cx: &mut Context<Self>) {
        self.chosen.clear();
        self.keep_widths();
        self.measure();
        self.clamp();
        cx.notify();
    }

    fn place(&mut self) {
        let mut x = 0.;
        self.xs = std::iter::once(0.)
            .chain(self.widths.iter().map(|w| {
                x += w;
                x
            }))
            .collect();
    }

    fn widen(&mut self, col: usize, chars: usize) {
        if self.chosen.get(col).is_some_and(Option::is_some) {
            return;
        }
        let wanted = chars.min(MAX_CHARS) as f32 * self.text_px() * 0.6 + 2. * PAD;
        match self.widths.get_mut(col) {
            Some(w) if *w < wanted => *w = wanted,
            Some(_) => return,
            None => return self.measure(),
        }
        self.place();
    }

    fn view(&self) -> (f32, f32) {
        let size = self.body.size;
        ((f32::from(size.width) - GUTTER).max(0.), (f32::from(size.height) - ROW).max(0.))
    }

    fn max_scroll(&self) -> (f32, f32) {
        let (w, h) = self.view();
        let lines = self.table.rows().saturating_sub(self.first());
        ((self.xs.last().copied().unwrap_or(0.) - w).max(0.), (lines as f32 * ROW - h).max(0.))
    }

    fn clamp(&mut self) {
        let (rows, cols) = (self.table.rows().max(1), self.cols());
        let fit = |(r, c): (usize, usize)| (r.min(rows - 1), c.min(cols - 1));
        (self.cursor, self.anchor) = (fit(self.cursor), fit(self.anchor));
        self.more.iter_mut().for_each(|(a, b)| (*a, *b) = (fit(*a), fit(*b)));
        let (mx, my) = self.max_scroll();
        self.scroll = (self.scroll.0.clamp(0., mx), self.scroll.1.clamp(0., my));
    }

    fn y_of(&self, row: usize) -> f32 {
        match row.checked_sub(self.first()) {
            Some(line) => ROW + line as f32 * ROW - self.scroll.1,
            None => 0.,
        }
    }

    fn col_at(&self, x: f32) -> usize {
        self.xs.partition_point(|&edge| edge <= x).saturating_sub(1).min(self.cols() - 1)
    }

    fn show(&mut self, (row, col): (usize, usize)) {
        let (w, h) = self.view();
        let (row, col) = (row.min(self.last_row()), col.min(self.cols() - 1));
        let (left, right) = (self.xs[col], self.xs[col + 1]);
        if left < self.scroll.0 {
            self.scroll.0 = left;
        } else if right > self.scroll.0 + w {
            self.scroll.0 = right - w;
        }
        if let Some(line) = row.checked_sub(self.first()) {
            let (top, bottom) = (line as f32 * ROW, (line + 1) as f32 * ROW);
            if top < self.scroll.1 {
                self.scroll.1 = top;
            } else if bottom > self.scroll.1 + h {
                self.scroll.1 = bottom - h;
            }
        }
        self.clamp();
    }

    fn selection(&self) -> (Range<usize>, Range<usize>) {
        Self::span(self.anchor, self.cursor)
    }

    fn span((r0, c0): (usize, usize), (r1, c1): (usize, usize)) -> (Range<usize>, Range<usize>) {
        (r0.min(r1)..r0.max(r1) + 1, c0.min(c1)..c0.max(c1) + 1)
    }

    fn selections(&self) -> Vec<(Range<usize>, Range<usize>)> {
        let mut all: Vec<_> = self.more.iter().map(|&(a, b)| Self::span(a, b)).chain([self.selection()]).collect();
        all.sort_by_key(|(rows, cols)| (rows.start, cols.start));
        all.dedup();
        all
    }

    pub fn whereabouts(&self) -> ((usize, usize), (f32, f32)) {
        (self.cursor, self.scroll)
    }

    pub fn set_view(&mut self, cursor: (usize, usize), scroll: (f32, f32), cx: &mut Context<Self>) {
        (self.cursor, self.anchor, self.by_col) = (cursor, cursor, false);
        self.more.clear();
        self.clamp();
        self.scroll = scroll;
        cx.notify();
    }

    fn select_to(&mut self, to: (usize, usize), extend: bool, cx: &mut Context<Self>) {
        (self.cursor, self.by_col) = (to, false);
        if !extend {
            self.anchor = to;
            self.more.clear();
        }
        self.show(to);
        cx.notify();
    }

    fn go(&mut self, rows: isize, cols: isize, extend: bool, cx: &mut Context<Self>) {
        self.finish(cx);
        let (r, c) = self.cursor;
        let to = (
            r.saturating_add_signed(rows).min(self.table.rows().max(1) - 1),
            c.saturating_add_signed(cols).min(self.cols() - 1),
        );
        self.select_to(to, extend, cx);
    }

    fn page(&self) -> isize {
        ((self.view().1 / ROW) as isize - 1).max(1)
    }

    fn last_row(&self) -> usize {
        self.table.rows().max(1) - 1
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        self.finish(cx);
        self.more.clear();
        (self.anchor, self.cursor, self.by_col) = ((self.last_row(), self.cols() - 1), (0, 0), false);
        cx.notify();
    }

    fn visible(&self, window: gpui::Size<Pixels>) -> (Range<usize>, Range<usize>) {
        let (vw, vh) = self.view();
        let (vw, vh) = (vw.max(f32::from(window.width) - GUTTER), vh.max(f32::from(window.height) - ROW));
        let c0 = self.col_at(self.scroll.0);
        let c1 = (self.col_at(self.scroll.0 + vw) + 1).min(self.cols());
        let r0 = self.first() + (self.scroll.1 / ROW) as usize;
        let r1 = (r0 + (vh / ROW).ceil() as usize + 2).min(self.table.rows());
        (r0..r1, c0..c1)
    }

    fn measured(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if bounds != self.body {
            self.body = bounds;
            self.clamp();
            let this = cx.entity();
            cx.defer(move |cx| this.update(cx, |_, cx| cx.notify()));
        }
    }
}

#[cfg(test)]
impl Sheet {
    pub fn table(&self) -> &Table {
        &self.table
    }

    pub fn col_widths(&self) -> (Vec<f32>, Vec<Option<f32>>) {
        (self.widths.clone(), self.chosen.clone())
    }

    pub fn resizing(&self) -> bool {
        matches!(self.drag, Drag::Width { .. })
    }

    pub fn px_of(&self, chars: f32) -> f32 {
        widths::to_px(chars, self.text_px(), PAD)
    }

    #[cfg(test)]
    pub fn spot(&self, r: usize, c: usize) -> Point<Pixels> {
        let x = GUTTER + (self.xs[c] + self.xs[c + 1]) / 2. - self.scroll.0;
        let y = ROW + (r - self.first()) as f32 * ROW + ROW / 2. - self.scroll.1;
        self.body.origin + gpui::point(px(x), px(y))
    }

    #[cfg(test)]
    pub fn picked(&self) -> Vec<(Range<usize>, Range<usize>)> {
        self.selections()
    }

    pub fn view_state(&self) -> ((f32, f32), (Range<usize>, Range<usize>)) {
        (self.scroll, self.selection())
    }

    pub fn scroll_by(&mut self, dx: f32, dy: f32) {
        self.scroll = (self.scroll.0 + dx, self.scroll.1 + dy);
        self.clamp();
    }

    pub fn pick(&mut self, what: &str, n: usize, cx: &mut Context<Self>) {
        match what {
            "col" => self.pick_col(n, false, cx),
            "row" => self.pick_row(n, false, cx),
            _ => self.select_all(cx),
        }
    }

    pub fn unmeasured(&mut self) -> (Range<usize>, Range<usize>) {
        self.body = Bounds::default();
        self.visible(gpui::size(px(800.), px(600.)))
    }
}

#[cfg(test)]
mod tests {
    use super::summary;

    #[test]
    fn the_summary_counts_rows_and_columns() {
        assert_eq!(summary(6, 5), "6 lignes · 5 colonnes");
        assert_eq!(summary(0, 0), "0 ligne · 0 colonne");
        assert_eq!(summary(1, 1), "1 ligne · 1 colonne");
        assert_eq!(summary(2, 2), "2 lignes · 2 colonnes");
        assert_eq!(summary(300_000, 1_000), "300\u{202f}000 lignes · 1\u{202f}000 colonnes");
    }
}
