use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Drag {
    None,
    Cells,
    Rows,
    Cols,
    Bar(bool),
    Width { col: usize, from: f32, start: f32, before: Option<f32>, at: f32 },
}

pub(super) enum Hit {
    Cell(usize, usize),
    Row(usize),
    Col(usize),
    Corner,
    Bar(bool),
    Edge(usize),
}

impl Sheet {
    pub(super) fn press_edit(&mut self, at: usize, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        let Some(line) = &mut self.edit else { return };
        match e.click_count {
            0 | 1 if e.modifiers.shift => line.extend(at),
            0 | 1 => line.place(at),
            2 => line.select_word(at),
            _ => line.select_all(),
        }
        cx.notify();
    }

    pub(super) fn hit(&self, p: Point<Pixels>) -> Hit {
        let (x, y) = (f32::from(p.x - self.body.origin.x), f32::from(p.y - self.body.origin.y));
        let (w, h) = (f32::from(self.body.size.width), f32::from(self.body.size.height));
        let (mx, my) = self.max_scroll();
        if my > 0. && x > w - EDGE && y > ROW {
            return Hit::Bar(true);
        }
        if mx > 0. && y > h - EDGE && x > GUTTER {
            return Hit::Bar(false);
        }
        if y < ROW && x >= GUTTER {
            let at = x - GUTTER + self.scroll.0;
            let c = self.col_at(at);
            let near = |edge: f32| (edge - at).abs() <= HANDLE;
            if near(self.xs[c + 1]) {
                return Hit::Edge(c);
            }
            if c > 0 && near(self.xs[c]) {
                return Hit::Edge(c - 1);
            }
        }
        let col = (x >= GUTTER).then(|| self.col_at(x - GUTTER + self.scroll.0));
        let last = self.table.rows().max(1) - 1;
        let row = (y >= ROW).then(|| (self.first() + ((y - ROW + self.scroll.1) / ROW) as usize).min(last));
        match (row, col) {
            (None, None) => Hit::Corner,
            (None, Some(c)) => Hit::Col(c),
            (Some(r), None) => Hit::Row(r),
            (Some(r), Some(c)) => Hit::Cell(r, c),
        }
    }

    pub(super) fn press(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.finish(cx);
        let extend = e.modifiers.shift;
        let hit = self.hit(e.position);
        let adding = e.modifiers.secondary(cx);
        let mut kept = std::mem::take(&mut self.more);
        match hit {
            Hit::Cell(..) | Hit::Row(_) | Hit::Col(_) if adding && !extend => kept.push((self.anchor, self.cursor)),
            Hit::Bar(_) | Hit::Edge(_) => {}
            _ if adding || extend => {}
            _ => kept.clear(),
        }
        if matches!(hit, Hit::Corner) {
            kept.clear();
        }
        match hit {
            Hit::Cell(r, c) => {
                self.drag = Drag::Cells;
                self.select_to((r, c), extend, cx);
                if e.click_count >= 2 {
                    self.begin_edit(None, cx);
                }
            }
            Hit::Row(r) => {
                self.drag = Drag::Rows;
                self.pick_row(r, extend, cx);
            }
            Hit::Col(c) => {
                self.drag = Drag::Cols;
                self.pick_col(c, extend, cx);
                if e.click_count >= 2 && self.format.header {
                    self.select_to((0, c), false, cx);
                    self.begin_edit(None, cx);
                }
            }
            Hit::Corner => self.select_all(cx),
            Hit::Edge(c) if e.click_count >= 2 => {
                self.fit_cols(&[c]);
                cx.notify();
            }
            Hit::Edge(col) => {
                let x = f32::from(e.position.x);
                self.drag = Drag::Width {
                    col,
                    from: x,
                    start: self.widths[col],
                    before: self.chosen.get(col).copied().flatten(),
                    at: x,
                };
                cx.notify();
            }
            Hit::Bar(vertical) => {
                self.drag = Drag::Bar(vertical);
                self.drag_bar(e.position, vertical, cx);
            }
        }
        self.more = kept;
    }

    pub(super) fn drag_to(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            return self.let_go(cx);
        }
        if let Drag::Width { col, from, start, before, .. } = self.drag {
            let x = f32::from(e.position.x);
            self.drag = Drag::Width { col, from, start, before, at: x };
            self.set_width(col, start + x - from, false);
            return cx.notify();
        }
        let at = self.hit(e.position);
        match (self.drag, at) {
            (Drag::Cells, Hit::Cell(r, c)) => self.select_to((r, c), true, cx),
            (Drag::Rows, Hit::Cell(r, _) | Hit::Row(r)) => self.pick_row(r, true, cx),
            (Drag::Cols, Hit::Cell(_, c) | Hit::Col(c)) => self.pick_col(c, true, cx),
            (Drag::Bar(vertical), _) => self.drag_bar(e.position, vertical, cx),
            _ => {}
        }
    }

    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        if matches!(self.drag, Drag::Width { .. }) {
            self.keep_widths();
            cx.notify();
        }
        self.drag = Drag::None;
    }

    pub(super) fn cancel_width(&mut self, cx: &mut Context<Self>) -> bool {
        let Drag::Width { col, before, .. } = self.drag else {
            return false;
        };
        self.drag = Drag::None;
        self.chosen[col] = before;
        self.measure();
        self.clamp();
        cx.notify();
        true
    }

    pub(super) fn drag_bar(&mut self, p: Point<Pixels>, vertical: bool, cx: &mut Context<Self>) {
        let (mx, my) = self.max_scroll();
        let (w, h) = (f32::from(self.body.size.width), f32::from(self.body.size.height));
        if vertical {
            let y = f32::from(p.y - self.body.origin.y) - ROW;
            self.scroll.1 = (y / (h - ROW).max(1.)).clamp(0., 1.) * my;
        } else {
            let x = f32::from(p.x - self.body.origin.x) - GUTTER;
            self.scroll.0 = (x / (w - GUTTER).max(1.)).clamp(0., 1.) * mx;
        }
        cx.notify();
    }

    pub(super) fn wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let mut delta = e.delta.pixel_delta(px(ROW));
        if e.modifiers.shift && delta.x == px(0.) {
            delta = Point { x: delta.y, y: px(0.) };
        }
        self.scroll = (self.scroll.0 - f32::from(delta.x), self.scroll.1 - f32::from(delta.y));
        self.clamp();
        cx.notify();
    }

    pub(super) fn pick_col(&mut self, c: usize, extend: bool, cx: &mut Context<Self>) {
        self.finish(cx);
        let from = if extend { self.anchor.1 } else { c };
        (self.anchor, self.cursor, self.by_col) = ((self.last_row(), from), (0, c), true);
        cx.notify();
    }

    pub(super) fn pick_row(&mut self, r: usize, extend: bool, cx: &mut Context<Self>) {
        self.finish(cx);
        let from = if extend { self.anchor.0 } else { r };
        (self.anchor, self.cursor, self.by_col) = ((from, self.cols() - 1), (r, 0), false);
        cx.notify();
    }
}
