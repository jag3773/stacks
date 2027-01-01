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
        OpenRow,
        OpenRowAside,
        EditCell,
        SelectAll,
        Release,
        FilterRows,
        SortUp,
        SortDown,
        NextView,
        PreviousView,
        CopyLinks
    ]
);

pub enum ListEvent {
    Open(VaultPath, bool),
    Follow(Link, bool),
    Edit(CellEdit),
    Unwritable,
    Act(&'static str, Vec<VaultPath>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CellEdit {
    pub note: VaultPath,
    pub property: String,
    pub was: PropertyValue,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Typed(String),
    Set(PropertyValue),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatchAction {
    pub id: &'static str,
    pub label: SharedString,
    pub least: usize,
}

type IsOne = Box<dyn Fn(&VaultPath) -> bool>;

pub struct ListView {
    focus: FocusHandle,
    theme: Theme,
    path: PathBuf,
    title: Option<SharedString>,
    index: Option<Arc<VaultIndex>>,
    state: u64,
    base: Result<Arc<BaseConfig>, SharedString>,
    view: usize,
    sort: Option<BaseSort>,
    filter: Entity<Field>,
    shown: Arc<Shown>,
    stale: Stale,
    loading: bool,
    at: (usize, usize),
    anchor: Option<usize>,
    selected: HashSet<VaultPath>,
    all: bool,
    written: HashMap<(VaultPath, String), (PropertyValue, u64)>,
    typing: Option<Typing>,
    actions: Vec<BatchAction>,
    own_actions: Option<(IsOne, Vec<BatchAction>)>,
    head_actions: Vec<BatchAction>,
    list: UniformListScrollHandle,
    across: ScrollHandle,
    bar: Rc<Cell<Pixels>>,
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

    pub fn set_actions(&mut self, actions: Vec<BatchAction>) {
        self.actions = actions;
    }

    pub fn set_own_actions(&mut self, is: impl Fn(&VaultPath) -> bool + 'static, actions: Vec<BatchAction>) {
        self.own_actions = Some((Box::new(is), actions));
    }

    pub fn set_head_actions(&mut self, actions: Vec<BatchAction>, cx: &mut Context<Self>) {
        if self.head_actions != actions {
            self.head_actions = actions;
            cx.notify();
        }
    }

    pub fn set_title(&mut self, title: Option<&'static str>, cx: &mut Context<Self>) {
        let title = title.map(SharedString::from);
        if self.title != title {
            self.title = title;
            cx.notify();
        }
    }

    pub fn heading(&self) -> SharedString {
        let of_file = || self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned().into();
        self.title.clone().unwrap_or_else(of_file)
    }

    pub fn moved(&mut self, to: PathBuf) {
        self.path = to;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn bar_reach(&self) -> Pixels {
        if self.selected.is_empty() { gpui::px(0.) } else { self.bar.get() }
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx) || self.filter.focus_handle(cx).is_focused(window)
    }

    pub fn show_view(&mut self, view: usize, cx: &mut Context<Self>) {
        self.commit(cx);
        if view == self.view || view >= self.base.as_ref().map_or(0, |base| base.views.len()) {
            return;
        }
        (self.view, self.sort, self.at, self.anchor) = (view, None, (0, 0), None);
        self.list.scroll_to_item(0, gpui::ScrollStrategy::Top);
        self.reload(cx);
    }

    pub fn sort_by(&mut self, column: usize, descending: Option<bool>, cx: &mut Context<Self>) {
        let Some(column) = self.shown.rows.columns.get(column) else { return };
        self.sort = descending.map(|descending| BaseSort { property: column.id.clone(), descending });
        self.reload(cx);
    }

    fn turn_sort(&mut self, column: usize, cx: &mut Context<Self>) {
        self.commit(cx);
        let next = match self.sort.is_some().then(|| self.sorted(column)).flatten() {
            None => Some(false),
            Some(false) => Some(true),
            Some(true) => None,
        };
        self.sort_by(column, next, cx);
    }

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

    fn value<'a>(&'a self, row: &'a Row, column: usize) -> &'a PropertyValue {
        let property = self.shown.rows.columns[column].property();
        let written = property
            .filter(|_| !self.written.is_empty())
            .and_then(|property| self.written.get(&(row.path.clone(), property.to_string())));
        written.map_or(&row.cells[column], |(value, _)| value)
    }
}
