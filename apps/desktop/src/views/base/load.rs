//! Reading the base and its rows, off the UI thread: one reading at a time, and the last thing asked is always read.

use super::*;
use logic::front::is_date;
use logic::{base::parse_base, lang::tr, table::is_code};
use query::{RowSet, View};

use crate::views::{properties::pieces, sheet::ems};

/// How many rows, at most, give the columns their width.
const SAMPLE: usize = 200;
/// The longest text a column is made for, in characters.
const LONGEST: usize = 44;

/// What must be read again.
#[derive(Default)]
pub(super) struct Stale {
    /// The base and its rows.
    pub(super) rows: bool,
    /// Which of the rows the typed filter keeps.
    pub(super) lines: bool,
}

/// How the values of a column make it look and behave.
pub(super) struct Look {
    /// Its width, in em.
    pub(super) wide: f32,
    /// It holds only identifiers.
    pub(super) codes: bool,
    /// It holds only yes and no, and at least one of them: a note without the property has a box to check too.
    pub(super) boxes: bool,
}

/// The rows as they are drawn. All that grows with them is made off the UI thread, and dropped there.
#[derive(Default)]
pub(super) struct Shown {
    pub(super) rows: Arc<RowSet>,
    /// Where each note is among the rows.
    pub(super) places: Arc<HashMap<VaultPath, usize>>,
    pub(super) columns: Arc<Vec<Look>>,
    pub(super) lines: Vec<Line>,
    /// How many notes the lines show.
    pub(super) count: usize,
    /// The line of each row, if the filter keeps it.
    line_of: Vec<Option<usize>>,
    /// The filter the lines were kept with.
    pub(super) filter: String,
    /// The rows were read, once at least.
    pub(super) read: bool,
}

impl Shown {
    pub(super) fn line_of(&self, note: &VaultPath) -> Option<usize> {
        self.line_of[*self.places.get(note)?]
    }
}

/// What one reading needs.
struct Ask {
    index: Arc<VaultIndex>,
    path: PathBuf,
    view: usize,
    sort: Option<BaseSort>,
    filter: String,
    /// The rows there are, when only the lines are asked.
    kept: Option<Arc<Shown>>,
}

type Answer = (Option<Result<Arc<BaseConfig>, SharedString>>, Shown);

impl Ask {
    fn answer(self) -> Answer {
        if let Some(kept) = &self.kept {
            let shown = Shown {
                rows: kept.rows.clone(),
                places: kept.places.clone(),
                columns: kept.columns.clone(),
                read: true,
                ..Shown::default()
            };
            return (None, self.lined(shown));
        }
        let base = match self.base() {
            Ok(base) => Arc::new(base),
            Err(why) => return (Some(Err(why.into())), Shown { read: true, ..Shown::default() }),
        };
        // A view taken out of the file: the first one shows.
        let view = if self.view < base.views.len() { self.view } else { 0 };
        let asked = View::new(&base, view, self.sort.as_ref().map(std::slice::from_ref));
        let rows = self.index.read(|index| asked.rows(index));
        let shown = Shown {
            places: Arc::new(rows.rows.iter().enumerate().map(|(i, row)| (row.path.clone(), i)).collect()),
            columns: Arc::new(columns(&rows)),
            rows: Arc::new(rows),
            read: true,
            ..Shown::default()
        };
        (Some(Ok(base)), self.lined(shown))
    }

    fn base(&self) -> Result<BaseConfig, String> {
        let vault = self.index.vault();
        let path =
            vault.relative(&self.path).ok_or_else(|| tr("It is not in the vault", "Il n'est pas dans le coffre"))?;
        let (text, _) = vault.read_text_stamped(&path).map_err(|e| e.why().to_string())?;
        parse_base(&text).map_err(|e| e.to_string())
    }

    fn lined(self, mut shown: Shown) -> Shown {
        shown.lines = shown.rows.lines(&self.filter);
        shown.line_of = vec![None; shown.rows.rows.len()];
        for (at, line) in shown.lines.iter().enumerate() {
            if let Line::Row(row) = line {
                shown.line_of[*row] = Some(at);
                shown.count += 1;
            }
        }
        shown.filter = self.filter;
        shown
    }
}

/// The text of a cell as it is read: a link shows its name, not where it leads.
fn shown(text: &str) -> String {
    pieces(text).into_iter().map(|(shown, _)| shown).collect()
}

fn columns(rows: &RowSet) -> Vec<Look> {
    // From one end to the other: the first rows of a sorted list are all alike.
    let sample: Vec<_> = rows.rows.iter().step_by(rows.rows.len() / SAMPLE + 1).collect();
    let column = |(c, column): (usize, &query::Column)| {
        let texts: Vec<String> =
            sample.iter().map(|row| shown(&row.cells[c].text())).filter(|text| !text.is_empty()).collect();
        let codes = !column.opens() && !texts.is_empty() && texts.iter().all(|text| is_code(text))
            // Years and dates align in the text font too; identifiers read better in the other.
            && texts.iter().any(|text| text.chars().any(char::is_alphabetic));
        // A date has its icon, and a word a little room: the widths of the letters are estimates.
        let wide = |text: &String| ems(text, codes, LONGEST) + if is_date(text) { 1.6 } else { 0.4 };
        let longest = texts.iter().map(wide).fold(0., f32::max);
        // The arrow of the sort has its place beside the title.
        let wide = longest.max(ems(&column.title, false, LONGEST) + 1.2).clamp(4., 26.);
        // Every row, not the sample: one that is no box makes it a column to type in.
        let mut said = rows.rows.iter().map(|row| &row.cells[c]).filter(|value| !value.is_empty()).peekable();
        let boxes = said.peek().is_some() && said.all(|value| matches!(value, PropertyValue::Bool(_)));
        Look { wide, codes, boxes }
    };
    rows.columns.iter().enumerate().map(column).collect()
}

impl ListView {
    /// The index of the vault, and the state it is in: when either changed, the rows are read again.
    pub fn follow(&mut self, index: &Arc<VaultIndex>, state: u64, cx: &mut Context<Self>) {
        let same = self.index.as_ref().is_some_and(|known| Arc::ptr_eq(known, index));
        if !same || self.state != state {
            (self.index, self.state) = (Some(index.clone()), state);
            self.reload(cx);
        }
    }

    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.stale.rows = true;
        self.load(cx);
    }

    pub(super) fn refilter(&mut self, cx: &mut Context<Self>) {
        self.stale.lines = true;
        self.load(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.index.clone().filter(|_| !self.loading && (self.stale.rows || self.stale.lines)) else {
            return;
        };
        let rows = std::mem::take(&mut self.stale).rows;
        let ask = Ask {
            index,
            path: self.path.clone(),
            view: self.view,
            sort: self.sort.clone(),
            filter: self.filter.read(cx).text().to_string(),
            kept: (!rows).then(|| self.shown.clone()),
        };
        let (state, view) = (self.state, self.view);
        self.loading = true;
        cx.spawn(async move |this, cx| {
            let (base, shown) = cx.background_executor().spawn(async move { ask.answer() }).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                // Another view was asked meanwhile: its rows come next, and these are not its own.
                if this.view == view {
                    this.take(base, shown, state, cx);
                }
                this.load(cx);
            })
            .ok();
        })
        .detach();
    }

    fn take(
        &mut self,
        base: Option<Result<Arc<BaseConfig>, SharedString>>,
        shown: Shown,
        state: u64,
        cx: &mut Context<Self>,
    ) {
        if let Some(base) = base {
            self.view = if base.as_ref().is_ok_and(|base| self.view < base.views.len()) { self.view } else { 0 };
            self.base = base;
            self.written.retain(|_, (_, then)| *then >= state);
        }
        let here = self.row_at(self.at.0).map(|row| row.path.clone());
        let old = std::mem::replace(&mut self.shown, Arc::new(shown));
        // To free the rows of a big vault takes longer than a frame.
        cx.background_executor().spawn(async move { drop(old) }).detach();
        // The keys stay on the note they were on; when it went, on the line that took its place.
        let line = here.and_then(|note| self.shown.line_of(&note));
        self.at.1 = self.at.1.min(self.shown.rows.columns.len().saturating_sub(1));
        match line {
            Some(line) => self.at.0 = line,
            None => self.settle_cursor(),
        }
        self.anchor = None;
        let places = self.shown.places.clone();
        self.selected.retain(|note| places.contains_key(note));
        self.weigh();
        if self.typing.as_ref().is_some_and(|typing| self.shown.line_of(&typing.note).is_none()) {
            self.commit(cx);
        }
        cx.notify();
    }
}
