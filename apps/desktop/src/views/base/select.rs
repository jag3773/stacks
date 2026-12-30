//! Which row has the keys, and which notes are selected.

use super::*;
use gpui::ScrollStrategy;

impl ListView {
    /// The selected notes, in the order of the rows: what the bar acts on. The filter hides some without letting go
    /// of them.
    pub fn selected(&self) -> Vec<VaultPath> {
        let mut notes: Vec<(usize, &VaultPath)> =
            self.selected.iter().filter_map(|note| Some((*self.shown.places.get(note)?, note))).collect();
        notes.sort_unstable();
        notes.into_iter().map(|(_, note)| note.clone()).collect()
    }

    /// How many the bar says.
    #[cfg(test)]
    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    /// The selected notes, or the one that has the keys.
    pub(super) fn aimed(&self) -> Vec<VaultPath> {
        match self.selected.is_empty() {
            true => self.row_at(self.at.0).map(|row| row.path.clone()).into_iter().collect(),
            false => self.selected(),
        }
    }

    pub(super) fn toggle(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(note) = self.row_at(line).map(|row| row.path.clone()) else { return };
        if !self.selected.remove(&note) {
            self.selected.insert(note);
        }
        (self.at.0, self.anchor) = (line, None);
        self.weigh();
        // The bar that comes takes the bottom of the table: the row just ticked stays in sight.
        self.list.scroll_to_item(line, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Whether every row shown is selected. To count is not enough: the filter hides selected notes.
    pub(super) fn weigh(&mut self) {
        let shown = &self.shown;
        let on = |line: &Line| match line {
            Line::Row(row) => self.selected.contains(&shown.rows.rows[*row].path),
            Line::Group(..) => true,
        };
        self.all = shown.count > 0 && self.selected.len() >= shown.count && shown.lines.iter().all(on);
    }

    /// All the notes shown, or none of them when they all are: made aside, a big vault has many.
    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown.clone();
        if self.all {
            // Those the filter hides stay selected.
            self.selected.retain(|note| shown.line_of(note).is_none());
            self.anchor = None;
            self.weigh();
            return cx.notify();
        }
        cx.spawn(async move |this, cx| {
            let of = shown.clone();
            let work = async move {
                let row = |line: &Line| match line {
                    Line::Row(row) => Some(of.rows.rows[*row].path.clone()),
                    Line::Group(..) => None,
                };
                of.lines.iter().filter_map(row).collect::<HashSet<_>>()
            };
            let all = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                // Other rows came meanwhile: these are perhaps no longer all, nor all there.
                if Arc::ptr_eq(&this.shown, &shown) {
                    this.selected.extend(all);
                    this.weigh();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        (self.selected, self.anchor, self.all) = (HashSet::new(), None, false);
        cx.notify();
    }

    /// The selection goes from where Shift was first held to `line`.
    pub(super) fn extend(&mut self, line: usize, cx: &mut Context<Self>) {
        let anchor = *self.anchor.get_or_insert(self.at.0);
        let range = |to: usize| anchor.min(to)..=anchor.max(to);
        for line in range(self.at.0) {
            if let Some(row) = self.row_at(line) {
                let note = row.path.clone();
                self.selected.remove(&note);
            }
        }
        for line in range(line) {
            if let Some(row) = self.row_at(line) {
                let note = row.path.clone();
                self.selected.insert(note);
            }
        }
        self.at.0 = line;
        self.weigh();
        self.show_cursor(cx);
    }

    /// The row `by` lines further, past the heads of groups; the last one at the end.
    pub(super) fn beyond(&self, by: isize) -> usize {
        let last = self.shown.lines.len().saturating_sub(1);
        let to = self.at.0.saturating_add_signed(by).min(last);
        let row = |line: &usize| matches!(self.shown.lines.get(*line), Some(Line::Row(_)));
        let (up, down) = ((0..=to).rev().find(row), (to..=last).find(row));
        if by < 0 { up.or(down) } else { down.or(up) }.unwrap_or(0)
    }

    pub(super) fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        (self.at.0, self.anchor) = (self.beyond(by), None);
        self.show_cursor(cx);
    }

    pub(super) fn settle_cursor(&mut self) {
        self.at.0 = self.beyond(0);
    }

    /// The rows in a page: a little less than what is in sight, so that one stays.
    pub(super) fn page(&self) -> isize {
        let high = self.list.0.borrow().base_handle.bounds().size.height;
        ((high / self.theme.px(render::ROW)) as isize - 1).max(1)
    }

    pub(super) fn show_cursor(&mut self, cx: &mut Context<Self>) {
        // The first row brings the head of its group along.
        let line = if self.at.0 == 1 && self.row_at(0).is_none() { 0 } else { self.at.0 };
        self.list.scroll_to_item(line, ScrollStrategy::Nearest);
        self.show_column();
        cx.notify();
    }

    /// Brings the column that has the keys into sight, when the table is wider than the window.
    fn show_column(&self) {
        let (view, offset) = (self.across.bounds().size.width, self.across.offset());
        if view <= gpui::px(0.) || self.across.max_offset().x <= gpui::px(0.) {
            return;
        }
        let left = self.wide_before(self.at.1);
        let right = left + self.wide(self.at.1);
        let x = -offset.x;
        let to = if left < x || right - left > view { left } else { (right - view).max(x) };
        // The first column comes with the boxes before it.
        let to = if self.at.1 == 0 { gpui::px(0.) } else { to };
        self.across.set_offset(gpui::point(-to, offset.y));
    }
}
