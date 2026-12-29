//! What was laid out: the lines of the note, and where its tables are.

use super::*;

/// Where a table's lines are on screen, for its handles and what was grabbed in it.
pub(super) struct Geo {
    /// Start of the table in the text.
    pub(super) start: usize,
    pub(super) frame: Bounds<Pixels>,
    /// X of the vertical lines (one more than columns), y of the horizontal ones
    /// (one more than shown rows: the header, then the body).
    pub(super) xs: Vec<Pixels>,
    pub(super) ys: Vec<Pixels>,
    /// Its commented rows, columns and cells.
    pub(super) notes: Notes,
}

/// A table handle: a column, a row, the corner (the whole table), or the "+" of a line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Col(usize),
    Row(usize),
    Corner,
    /// The line before column or row `n`: a click there inserts.
    JoinCol(usize),
    JoinRow(usize),
}

impl Geo {
    pub(super) fn cols(&self) -> usize {
        self.xs.len() - 1
    }

    pub(super) fn tall(&self) -> usize {
        self.ys.len() - 1
    }

    /// The column and the row above or beside which `at` is, up to `GRIP_REACH` from the table.
    pub(super) fn near(&self, at: Point<Pixels>) -> Near {
        let f = self.frame;
        // The last line counts for the last column (or row): its "+" shows there.
        let along = |lines: &[Pixels], v: Pixels| {
            (0..lines.len() - 1)
                .find(|&i| v >= lines[i] && (v < lines[i + 1] || (i + 2 == lines.len() && v <= lines[i + 1])))
        };
        let (above, aside) =
            (at.y >= f.top() - GRIP_REACH && at.y <= f.bottom(), at.x >= f.left() - GRIP_REACH && at.x <= f.right());
        Near {
            col: along(&self.xs, at.x).filter(|_| above && at.x >= f.left() && at.x <= f.right()),
            row: along(&self.ys, at.y).filter(|_| aside && at.y >= f.top() && at.y <= f.bottom()),
            corner: at.x >= f.left() - GRIP_REACH
                && at.x <= f.left() + px(16.)
                && at.y >= f.top() - GRIP_REACH
                && at.y <= f.top() + px(16.),
        }
    }

    /// The handles and their zone, in the order used to find the one that gets a click.
    pub(super) fn parts(&self) -> Vec<(Part, Bounds<Pixels>)> {
        let f = self.frame;
        let shown = |x: Pixels| x >= f.left() - px(1.) && x <= f.right() + px(1.);
        // The corner first: it wins over the "+" of the first line, which brushes it.
        let mut parts =
            vec![(Part::Corner, Bounds::new(f.origin - point(GRIP + GRIP_GAP, GRIP + GRIP_GAP), size(GRIP, GRIP)))];
        for (b, &x) in self.xs.iter().enumerate().filter(|(_, x)| shown(**x)) {
            parts.push((Part::JoinCol(b), Bounds::new(point(x - px(6.), f.top() - px(18.)), size(px(12.), px(16.)))));
        }
        for (b, &y) in self.ys.iter().enumerate().skip(1) {
            parts.push((Part::JoinRow(b), Bounds::new(point(f.left() - px(18.), y - px(6.)), size(px(16.), px(12.)))));
        }
        // A badge in the middle of its column (or row), smaller if room is short.
        for c in 0..self.cols() {
            let (from, to) = (self.xs[c].max(f.left()), self.xs[c + 1].min(f.right()));
            let long = GRIP_LONG.min(to - from - px(12.));
            if long >= px(10.) {
                let mid = (from + to) / 2.;
                parts.push((
                    Part::Col(c),
                    Bounds::new(point(mid - long / 2., f.top() - GRIP - GRIP_GAP), size(long, GRIP)),
                ));
            }
        }
        for r in 0..self.tall() {
            let (from, to) = (self.ys[r], self.ys[r + 1]);
            let long = GRIP_LONG.min(to - from - px(8.));
            if long >= px(10.) {
                let mid = (from + to) / 2.;
                parts.push((
                    Part::Row(r),
                    Bounds::new(point(f.left() - GRIP - GRIP_GAP, mid - long / 2.), size(GRIP, long)),
                ));
            }
        }
        parts
    }

    /// Handle `part` shows: the pointer is on its column or row, or it holds what was grabbed.
    pub(super) fn visible(&self, part: Part, near: Near, pick: Option<&Pick>) -> bool {
        let (all_rows, all_cols) =
            pick.map_or((false, false), |p| (p.rows.len() == self.tall(), p.cols.len() == self.cols()));
        let held = |hold: bool, n: usize, range: Option<&Range<usize>>| hold && range.is_some_and(|r| r.contains(&n));
        match part {
            Part::Col(c) => near.col == Some(c) || held(all_rows, c, pick.map(|p| &p.cols)),
            Part::Row(r) => near.row == Some(r) || held(all_cols, r, pick.map(|p| &p.rows)),
            Part::Corner => near.corner || (all_rows && all_cols),
            // A "+" only shows under the pointer: its zone, near the handles, is enough.
            Part::JoinCol(_) | Part::JoinRow(_) => near.col.is_some() || near.row.is_some() || near.corner,
        }
    }

    /// The line closest to `at`, among those where a column (or a row) can land.
    pub(super) fn boundary(&self, part: Part, at: Point<Pixels>) -> usize {
        let (lines, at, first) = match part {
            Part::Col(_) => (&self.xs, at.x, 0),
            _ => (&self.ys, at.y, 1),
        };
        (first..lines.len()).min_by_key(|&b| (f32::from((lines[b] - at).abs()) * 100.) as i64).unwrap_or(first)
    }

    /// The `rows` × `cols` cells, in pixels.
    pub(super) fn cells(&self, rows: &Range<usize>, cols: &Range<usize>) -> Bounds<Pixels> {
        let (x0, x1) = (self.xs[cols.start.min(self.cols())], self.xs[cols.end.min(self.cols())]);
        let (y0, y1) = (self.ys[rows.start.min(self.tall())], self.ys[rows.end.min(self.tall())]);
        Bounds::new(point(x0, y0), size(x1 - x0, y1 - y0))
    }
}

/// A laid out logical line (it may take several visual lines).
pub(super) struct Row {
    pub(super) start: usize,
    pub(super) len: usize,
    pub(super) y: Pixels,
    pub(super) pad: Pixels,
    pub(super) lh: Pixels,
    pub(super) height: Pixels,
    pub(super) kind: Kind,
    /// Its styled text, shared with the line cache.
    pub(super) shaped: Rc<Shaped>,
    /// Picture the line points to, or figure (diagram, formula) it
    /// ends, drawn below, and its size on screen.
    pub(super) image: Option<(Arc<RenderImage>, Size<Pixels>)>,
    /// What the viewer shows when that image is enlarged (its button appears on hover).
    pub(super) enlarge: Option<Source>,
    /// The line opens a code block: it carries the copy button.
    pub(super) opens: bool,
    /// Room left under the last line of a table, or inside the fill of a code block or callout.
    pub(super) gap: Pixels,
    /// The line starts / ends a code block, a callout or a quote: its shape is rounded there.
    pub(super) head: bool,
    pub(super) foot: bool,
    /// Color of the `> [!TYPE]` callout the line is part of.
    pub(super) tint: Option<Hsla>,
    /// Table line wider than the page: how far its text is shifted to the left.
    pub(super) dx: Pixels,
    /// Table line shown as a grid: its cells, which wrap.
    pub(super) grid: Option<Rc<TableRow>>,
    /// The section of another note this line embeds, framed under it.
    pub(super) embed: Option<Rc<EmbedRow>>,
    /// Room under the title for the card of the properties (`Editor::seat_card`).
    pub(super) card: Pixels,
    /// The figure or the picture of the line cannot be read: what is said under it, in place of the picture.
    pub(super) broken: Option<&'static str>,
}

impl Row {
    /// Position on screen, relative to the left edge of the page.
    pub(super) fn pos(&self, i: usize) -> Point<Pixels> {
        let p = match &self.grid {
            Some(grid) => grid.pos(i.min(self.len), self.lh),
            None => match &self.shaped.lead {
                Some(lead) if i < lead.len => lead.line.position_for_index(i, self.lh).unwrap_or_default(),
                lead => {
                    let (skip, at) = lead.as_ref().map_or((0, px(0.)), |l| (l.len, l.width));
                    let p = self
                        .shaped
                        .line
                        .as_ref()
                        .and_then(|l| l.position_for_index(self.shown(i.min(self.len)) - skip, self.lh));
                    p.map_or_else(Default::default, |p| point(p.x + at, p.y))
                }
            },
        };
        point(p.x - self.dx, p.y)
    }

    /// Text byte → displayed text byte.
    pub(super) fn shown(&self, i: usize) -> usize {
        grid::shown(&self.shaped.subs, i)
    }

    /// Displayed text byte → text byte.
    pub(super) fn source(&self, i: usize) -> usize {
        grid::source(&self.shaped.subs, i)
    }

    pub(super) fn image_height(&self) -> Pixels {
        match (&self.image, self.broken) {
            (Some((_, s)), _) => s.height.max(COPY_SIZE) + IMAGE_GAP,
            (None, Some(_)) => BROKEN + IMAGE_GAP,
            _ => px(0.),
        }
    }

    /// Room taken under the line by its picture or its embedded section.
    pub(super) fn below(&self) -> Pixels {
        self.image_height() + self.embed.as_ref().map_or(px(0.), |e| e.height()) + self.card
    }

    /// Top of the picture's band: at least as tall as the enlarge button, so that a tiny
    /// picture's button never lands on the next line.
    pub(super) fn image_top(&self) -> Pixels {
        self.y + self.height - self.gap - self.image_height() + IMAGE_GAP
    }

    pub(super) fn index_at(&self, p: Point<Pixels>) -> usize {
        let p = point(p.x + self.dx, p.y);
        if let Some(grid) = &self.grid {
            return grid.index_at(p, self.lh);
        }
        if let Some(lead) = &self.shaped.lead {
            // On the marker (first visual line, left of the title), or in the title shifted by it.
            if p.y < self.lh && p.x < lead.width {
                return lead.line.closest_index_for_position(p, self.lh).unwrap_or_else(|i| i).min(lead.len);
            }
            let p = point(p.x - lead.width, p.y);
            return match self.shaped.line.as_ref().map(|l| l.closest_index_for_position(p, self.lh)) {
                Some(Ok(i) | Err(i)) => self.source(i + lead.len),
                None => lead.len,
            };
        }
        match &self.shaped.line {
            Some(l) => match l.closest_index_for_position(p, self.lh) {
                Ok(i) | Err(i) => self.source(i),
            },
            None => 0,
        }
    }

    pub(super) fn visual_rows(&self) -> i32 {
        match &self.grid {
            Some(grid) => grid.lines,
            None => (f32::from(self.height - self.pad - self.below() - self.gap) / f32::from(self.lh)).round() as i32,
        }
    }

    /// Visual lines of what contains byte `i`: the line, or a table cell.
    pub(super) fn lines_at(&self, i: usize) -> i32 {
        self.grid.as_ref().map_or_else(|| self.visual_rows(), |grid| grid.lines_at(i))
    }

    /// A table's dash line, or one of the front matter under its card: it is not seen.
    pub(super) fn hidden(&self) -> bool {
        self.height == px(0.) || self.grid.as_ref().is_some_and(|g| g.hidden())
    }

    /// Width of what is drawn.
    pub(super) fn content_width(&self) -> Pixels {
        match &self.grid {
            Some(grid) => grid.total(),
            None => {
                self.shaped.line.as_ref().map_or(px(0.), |l| l.width())
                    + self.shaped.lead.as_ref().map_or(px(0.), |l| l.width)
            }
        }
    }
}
