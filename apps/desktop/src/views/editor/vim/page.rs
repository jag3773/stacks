//! The note as Vim reads it, and its cursor as a block over a character.

use super::*;
use logic::vim::{StrText, TextRead, rest};

/// The text Vim sees, and where its lines are on the page.
pub(super) struct Page<'a> {
    editor: &'a Editor,
    base: usize,
    text: StrText<'a>,
}

impl TextRead for Page<'_> {
    fn len(&self) -> usize {
        self.text.len()
    }

    fn slice(&self, range: Range<usize>) -> String {
        self.text.slice(range)
    }

    fn cursor(&self) -> usize {
        self.text.cursor
    }

    fn byte(&self, at: usize) -> u8 {
        self.text.byte(at)
    }

    fn line_start(&self, at: usize) -> usize {
        self.text.line_start(at)
    }

    fn line_break(&self, at: usize) -> usize {
        self.text.line_break(at)
    }

    fn lays_out(&self) -> bool {
        !self.editor.stale() && !self.editor.rows.is_empty()
    }

    fn displayed(&self, at: usize, down: bool, aim: Option<usize>) -> Option<(usize, usize)> {
        let aim = aim.map(|bits| px(f32::from_bits(bits as u32)));
        let (to, x) = self.editor.displayed_line(at + self.base, down, aim)?;
        Some((to.checked_sub(self.base)?, f32::from(x).to_bits() as usize))
    }
}

impl Editor {
    /// Where the text Vim sees starts. A front matter that shows as a card is out of its reach: `gg` does not open
    /// it, `dgg` does not delete it.
    pub(in crate::views::editor) fn vim_base(&self) -> usize {
        if self.front.shown != front::Shown::Card {
            return 0;
        }
        let meta = md::front_matter(&self.content);
        if self.cursor() < meta && self.sel.is_empty() { 0 } else { meta }
    }

    pub(super) fn page(&self) -> Page<'_> {
        let base = self.vim.as_ref().map_or(0, |vim| vim.base).min(self.content.len());
        let cursor = self.cursor().max(base) - base;
        Page { editor: self, base, text: StrText { text: &self.content[base..], cursor } }
    }

    /// The character before `at` in its line, no further back than `from`.
    pub(in crate::views::editor) fn vim_rest(&self, at: usize, from: usize) -> usize {
        self.content[from..at].grapheme_indices(true).next_back().map_or(from, |(i, _)| from + i)
    }

    /// The character the block cursor covers; nothing in insert mode or without Vim.
    pub(in crate::views::editor) fn vim_block(&self) -> Option<usize> {
        if !self.vim_commands() {
            return None;
        }
        let vim = self.vim.as_ref()?;
        let whole = StrText { text: &self.content, cursor: self.cursor() };
        if self.sel.is_empty() {
            return Some(rest(&whole, self.cursor()));
        }
        // The end that moves is Vim's to know, unless the selection was made without it.
        let head = self.vim_state().and_then(|state| state.head()).filter(|_| vim.left == self.sel);
        Some(match head {
            Some(head) => self.clamp(head + vim.base),
            None if self.reversed => self.sel.start,
            None => self.vim_rest(self.sel.end, self.sel.start),
        })
    }

    /// What must be in sight: the end of the selection that moves.
    pub(in crate::views::editor) fn in_view(&self) -> usize {
        self.vim_block().unwrap_or_else(|| self.cursor())
    }

    /// Where the character at byte `i` of the line is drawn, from its text's corner, and its width.
    pub(in crate::views::editor) fn glyph(&self, row: &Row, i: usize) -> (Point<Pixels>, Pixels) {
        let thin = row.lh * 0.4;
        let text = &self.content[row.start..row.start + row.len];
        let Some(cluster) = text[i.min(text.len())..].graphemes(true).next() else { return (row.pos(i), thin) };
        let next = i + cluster.len();
        if let Some(grid) = &row.grid {
            return match grid.spans(i, next, row.lh).first() {
                Some(&(x, y, w)) => (point(x - row.dx, y), w.max(px(2.))),
                None => (row.pos(i), thin),
            };
        }
        let (a, b) = (row.pos(i), row.pos(next));
        if a.y == b.y {
            return (a, if b.x - a.x < px(1.) { thin } else { b.x - a.x });
        }
        // The first character after a wrap: its place reads as the end of the line before.
        let left = row.shaped.lead.as_ref().map_or(px(0.), |lead| lead.width) - row.dx;
        (point(left, b.y), (b.x - left).max(px(2.)))
    }

    /// One line down or up from `at` as the page shows them, aiming at `x`.
    fn displayed_line(&self, at: usize, down: bool, x: Option<Pixels>) -> Option<(usize, Pixels)> {
        let r = self.row_at(at)?;
        let row = &self.rows[r];
        let (place, _) = self.glyph(row, at - row.start);
        let x = x.unwrap_or(place.x);
        let (r, v) = self.beside(r, (place.y / row.lh).round() as i32, at - row.start, down)?;
        let row = &self.rows[r];
        let to = self.clamp(row.start + row.index_at(point(x, row.lh * (v as f32 + 0.5))));
        // Past the end of a line that wraps, the nearest place is the start of the next one.
        let past = (self.glyph(row, to - row.start).0.y / row.lh).round() as i32 > v;
        Some((if past { self.vim_rest(to, row.start) } else { to }, x))
    }

    /// The matches of the last search in the line.
    pub(in crate::views::editor) fn vim_lit(&self, line: Range<usize>) -> Vec<Range<usize>> {
        let Some(lit) = self.vim.as_ref().and_then(|vim| vim.lit.as_ref()) else { return Vec::new() };
        let found = lit.find_iter(&self.content[line.clone()]).filter(|found| !found.is_empty());
        found.map(|found| line.start + found.start()..line.start + found.end()).collect()
    }
}
