use super::*;
use logic::front::is_date;
use logic::{base::parse_base, lang::tr, table::is_code};
use query::{RowSet, View};

use crate::views::{properties::pieces, sheet::ems};

const SAMPLE: usize = 200;
const LONGEST: usize = 44;

#[derive(Default)]
pub(super) struct Stale {
    pub(super) rows: bool,
    pub(super) lines: bool,
}

pub(super) struct Look {
    pub(super) wide: f32,
    pub(super) codes: bool,
    pub(super) boxes: bool,
}

#[derive(Default)]
pub(super) struct Shown {
    pub(super) rows: Arc<RowSet>,
    pub(super) places: Arc<HashMap<VaultPath, usize>>,
    pub(super) columns: Arc<Vec<Look>>,
    pub(super) lines: Vec<Line>,
    pub(super) count: usize,
    line_of: Vec<Option<usize>>,
    pub(super) filter: String,
    pub(super) read: bool,
}

impl Shown {
    pub(super) fn line_of(&self, note: &VaultPath) -> Option<usize> {
        self.line_of[*self.places.get(note)?]
    }
}

struct Ask {
    index: Arc<VaultIndex>,
    path: PathBuf,
    view: usize,
    sort: Option<BaseSort>,
    filter: String,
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

fn shown(text: &str) -> String {
    pieces(text).into_iter().map(|(shown, _)| shown).collect()
}

fn columns(rows: &RowSet) -> Vec<Look> {
    let sample: Vec<_> = rows.rows.iter().step_by(rows.rows.len() / SAMPLE + 1).collect();
    let column = |(c, column): (usize, &query::Column)| {
        let texts: Vec<String> =
            sample.iter().map(|row| shown(&row.cells[c].text())).filter(|text| !text.is_empty()).collect();
        let codes = !column.opens()
            && !texts.is_empty()
            && texts.iter().all(|text| is_code(text))
            && texts.iter().any(|text| text.chars().any(char::is_alphabetic));
        let wide = |text: &String| ems(text, codes, LONGEST) + if is_date(text) { 1.6 } else { 0.4 };
        let longest = texts.iter().map(wide).fold(0., f32::max);
        let wide = longest.max(ems(&column.title, false, LONGEST) + 1.2).clamp(4., 26.);
        let mut said = rows.rows.iter().map(|row| &row.cells[c]).filter(|value| !value.is_empty()).peekable();
        let boxes = said.peek().is_some() && said.all(|value| matches!(value, PropertyValue::Bool(_)));
        Look { wide, codes, boxes }
    };
    rows.columns.iter().enumerate().map(column).collect()
}

impl ListView {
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
        cx.background_executor().spawn(async move { drop(old) }).detach();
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
