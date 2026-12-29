//! A `.base` file open as a list: one row per note, one column per property. The view asks the index itself, off
//! the UI thread, and says what to open or to write (`ListEvent`); the shell writes the notes. What a base may ask,
//! and what the rows are, is `crates/query`.

mod cells;
mod head;
mod keys;
mod load;
mod render;
mod select;
mod typing;

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, ScrollHandle, SharedString, Subscription,
    UniformListScrollHandle, Window, prelude::*,
};
use host::VaultIndex;
use logic::{
    base::{BaseConfig, BaseSort},
    front::PropertyValue,
    markdown::Link,
    path::VaultPath,
};
use query::{Line, Row};

use crate::{
    ui::theme::Theme,
    views::field::{Field, FieldEvent},
};

pub use keys::COPY_LINKS;
use load::{Shown, Stale};
use typing::Typing;

gpui::actions!(
    base,
    [
        RowUp,
        RowDown,
        CellLeft,
        CellRight,
        ExtendUp,
        ExtendDown,
        PageUp,
        PageDown,
        FirstRow,
        LastRow,
        /// Opens the note of the row.
        OpenRow,
        OpenRowAside,
        /// Rewrites the cell, or checks its box.
        EditCell,
        SelectAll,
        /// Lets go of the selection, then of the filter.
        Release,
        FilterRows,
        SortUp,
        SortDown,
        NextView,
        PreviousView,
        /// Links to the selected notes, or to the one of the row.
        CopyLinks
    ]
);

/// What the view asks of the shell.
pub enum ListEvent {
    /// With Shift: to the side.
    Open(VaultPath, bool),
    Follow(Link, bool),
    Edit(CellEdit),
    /// The value holds several lines, or a structure: it is written in the note.
    Unwritable,
    /// An action of the bar, by its id, and the notes it is for.
    Act(&'static str, Vec<VaultPath>),
}

/// A cell to rewrite.
#[derive(Clone, Debug, PartialEq)]
pub struct CellEdit {
    pub note: VaultPath,
    pub property: String,
    /// What the cell showed: the note may say something else by now.
    pub was: PropertyValue,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// As typed: the kind of the value in the note says what it becomes.
    Typed(String),
    Set(PropertyValue),
}

/// A button of the bar that shows while notes are selected.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchAction {
    pub id: &'static str,
    pub label: SharedString,
    /// With fewer notes selected, the button is dimmed.
    pub least: usize,
}

/// Whether a note is one of those.
type IsOne = Box<dyn Fn(&VaultPath) -> bool>;

pub struct ListView {
    focus: FocusHandle,
    theme: Theme,
    path: PathBuf,
    /// Its heading, when it is not the name of the file.
    title: Option<SharedString>,
    /// `None` until the index of the vault is open.
    index: Option<Arc<VaultIndex>>,
    /// The state of the index the rows were last asked in.
    state: u64,
    /// The base as last read, or why it cannot be.
    base: Result<Arc<BaseConfig>, SharedString>,
    /// The view shown, by its place in the base.
    view: usize,
    /// The order asked in the window, in place of the view's.
    sort: Option<BaseSort>,
    filter: Entity<Field>,
    shown: Arc<Shown>,
    stale: Stale,
    loading: bool,
    /// The line and the column that have the keys.
    at: (usize, usize),
    /// Where a selection made with Shift began.
    anchor: Option<usize>,
    selected: HashSet<VaultPath>,
    /// Every row shown is selected (`weigh`).
    all: bool,
    /// Cells just rewritten, shown until the index has read the note again: the state it was then in.
    written: HashMap<(VaultPath, String), (PropertyValue, u64)>,
    typing: Option<Typing>,
    actions: Vec<BatchAction>,
    /// Those of some notes only: the bar has them when one of these is selected.
    own_actions: Option<(IsOne, Vec<BatchAction>)>,
    head_actions: Vec<BatchAction>,
    list: UniformListScrollHandle,
    across: ScrollHandle,
    /// How far the bar of the selected notes, with the space around it, reached above the bottom of the window when it
    /// was last drawn.
    bar: Rc<Cell<Pixels>>,
    /// The events of the filter, listened to once there is a window to give the keys back in.
    heard: Option<Subscription>,
}

impl EventEmitter<ListEvent> for ListView {}

impl Focusable for ListView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ListView {
    pub fn new(path: PathBuf, theme: Theme, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| Field::new("", theme, cx).scrolling());
        Self {
            focus: cx.focus_handle(),
            theme,
            path,
            title: None,
            index: None,
            state: 0,
            base: Ok(Arc::default()),
            view: 0,
            sort: None,
            filter,
            shown: Arc::default(),
            stale: Stale::default(),
            loading: false,
            at: (0, 0),
            anchor: None,
            selected: HashSet::new(),
            all: false,
            written: HashMap::new(),
            typing: None,
            actions: Vec::new(),
            own_actions: None,
            head_actions: Vec::new(),
            list: UniformListScrollHandle::new(),
            across: ScrollHandle::new(),
            bar: Rc::default(),
            heard: None,
        }
    }

    pub fn sync(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            self.filter.update(cx, |filter, cx| filter.set_theme(theme, cx));
        }
    }

    /// The buttons offered for the selected notes.
    pub fn set_actions(&mut self, actions: Vec<BatchAction>) {
        self.actions = actions;
    }

    /// The buttons that take the place of these when the selected notes are ones `is` knows.
    pub fn set_own_actions(&mut self, is: impl Fn(&VaultPath) -> bool + 'static, actions: Vec<BatchAction>) {
        self.own_actions = Some((Box::new(is), actions));
    }

    /// The buttons beside the title, for no note in particular: the last is the main one. They say
    /// `ListEvent::Act` with no note.
    pub fn set_head_actions(&mut self, actions: Vec<BatchAction>, cx: &mut Context<Self>) {
        if self.head_actions != actions {
            self.head_actions = actions;
            cx.notify();
        }
    }

    /// The heading of the view; `None`: the name of its file.
    pub fn set_title(&mut self, title: Option<&'static str>, cx: &mut Context<Self>) {
        let title = title.map(SharedString::from);
        if self.title != title {
            self.title = title;
            cx.notify();
        }
    }

    /// What the view is headed with.
    pub fn heading(&self) -> SharedString {
        let of_file = || self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned().into();
        self.title.clone().unwrap_or_else(of_file)
    }

    /// The file was renamed, or moved.
    pub fn moved(&mut self, to: PathBuf) {
        self.path = to;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How far above the bottom of the window what floats over the page has to be, to leave the bar of the selected
    /// notes alone: it takes as many lines as its buttons need. None without a selection.
    pub fn bar_reach(&self) -> Pixels {
        if self.selected.is_empty() { gpui::px(0.) } else { self.bar.get() }
    }

    /// The view has the keys: its table, its filter or a cell being typed in.
    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx) || self.filter.focus_handle(cx).is_focused(window)
    }

    /// Shows another view of the base, from its top.
    pub fn show_view(&mut self, view: usize, cx: &mut Context<Self>) {
        self.commit(cx);
        if view == self.view || view >= self.base.as_ref().map_or(0, |base| base.views.len()) {
            return;
        }
        (self.view, self.sort, self.at, self.anchor) = (view, None, (0, 0), None);
        self.list.scroll_to_item(0, gpui::ScrollStrategy::Top);
        self.reload(cx);
    }

    /// Sorts the window by this column, without a word to the file; `None`: in the order of the view.
    pub fn sort_by(&mut self, column: usize, descending: Option<bool>, cx: &mut Context<Self>) {
        let Some(column) = self.shown.rows.columns.get(column) else { return };
        self.sort = descending.map(|descending| BaseSort { property: column.id.clone(), descending });
        self.reload(cx);
    }

    /// A click on a title: up, down, then the order of the view.
    fn turn_sort(&mut self, column: usize, cx: &mut Context<Self>) {
        self.commit(cx);
        let next = match self.sort.is_some().then(|| self.sorted(column)).flatten() {
            None => Some(false),
            Some(false) => Some(true),
            Some(true) => None,
        };
        self.sort_by(column, next, cx);
    }

    /// The rows are sorted by this column first: whether they go down.
    fn sorted(&self, column: usize) -> Option<bool> {
        let of_view = || self.base.as_ref().ok()?.views.get(self.view)?.sort.first();
        let sort = self.sort.as_ref().or_else(of_view)?;
        let bare = |id: &str| logic::base::note_property(id).map(str::to_string).ok_or(id.to_string());
        let id = &self.shown.rows.columns.get(column)?.id;
        (bare(&sort.property) == bare(id)).then_some(sort.descending)
    }

    #[cfg(test)]
    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    /// The lines as they read, for a test: the cells of a row, or the name of a group.
    #[cfg(test)]
    pub fn drawn(&self) -> Vec<String> {
        let text = |line: &Line| match line {
            Line::Row(row) => {
                let row = &self.shown.rows.rows[*row];
                (0..row.cells.len()).map(|c| self.value(row, c).text()).collect::<Vec<_>>().join("|")
            }
            Line::Group(group, count) => format!("{} ({count})", self.shown.rows.groups[*group].value.text()),
        };
        self.shown.lines.iter().map(text).collect()
    }

    fn row_at(&self, line: usize) -> Option<&Row> {
        match self.shown.lines.get(line)? {
            Line::Row(row) => self.shown.rows.rows.get(*row),
            Line::Group(..) => None,
        }
    }

    /// The value of a cell: what was just written in it, or what the index knows.
    fn value<'a>(&'a self, row: &'a Row, column: usize) -> &'a PropertyValue {
        let property = self.shown.rows.columns[column].property();
        let written = property
            .filter(|_| !self.written.is_empty())
            .and_then(|property| self.written.get(&(row.path.clone(), property.to_string())));
        written.map_or(&row.cells[column], |(value, _)| value)
    }
}
