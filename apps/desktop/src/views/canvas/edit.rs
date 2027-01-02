use super::*;

impl Canvas {
    pub(super) fn text_of(&mut self, id: u32) -> Option<&mut String> {
        if self.diagram.shape(id).is_some() {
            return self.diagram.shape_mut(id).map(|s| &mut s.text);
        }
        let slot = self.slot;
        self.diagram.link_mut(id).map(|l| l.text_mut(slot))
    }

    pub(super) fn start_editing(&mut self, id: u32, cx: &mut Context<Self>) {
        self.start_editing_slot(id, Slot::Middle, cx);
    }

    pub(super) fn start_editing_slot(&mut self, id: u32, slot: Slot, cx: &mut Context<Self>) {
        self.remember();
        self.context = None;
        self.slot = slot;
        if self.begin(id) {
            self.selected = vec![id];
        }
        cx.notify();
    }

    pub(super) fn begin(&mut self, id: u32) -> bool {
        self.editing = self.text_of(id).map(|text| Writing { id, field: Input::multiline(text.clone()) });
        self.editing.is_some()
    }

    pub(super) fn writing_id(&self) -> Option<u32> {
        self.editing.as_ref().map(|w| w.id)
    }

    pub(super) fn wrote(&mut self, cx: &mut Context<Self>) {
        let Some(Writing { id, field }) = &self.editing else { return };
        let (id, text) = (*id, field.text.clone());
        if let Some(target) = self.text_of(id) {
            *target = text;
        }
        self.changed(cx);
    }

    pub(super) fn next_text(&mut self, cx: &mut Context<Self>) {
        match (self.writing_id(), self.selected.as_slice()) {
            (Some(id), _) if self.diagram.link(id).is_some() => {
                self.slot = self.slot.next();
                self.begin(id);
                cx.notify();
            }
            (None, &[id]) if self.diagram.link(id).is_some() => self.start_editing_slot(id, Slot::Start, cx),
            (None, _) if self.tool == Tool::Select => cx.propagate(),
            _ => {}
        }
    }

    pub(super) fn stop_editing(&mut self, cx: &mut Context<Self>) {
        self.slot = Slot::Middle;
        if let Some(Writing { id, .. }) = self.editing.take() {
            let empty = self.diagram.shape(id).is_some_and(|s| s.form == Form::Text && s.text.trim().is_empty());
            if empty {
                self.diagram.remove(&[id]);
                self.selected.clear();
            }
            self.changed(cx);
        }
    }

    pub(super) fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(writing) = &mut self.editing else {
            if let Some(query) = &mut self.library {
                query.push_str(text);
                self.reset_cursor();
                cx.notify();
                return;
            }
            match text {
                "+" | "=" => self.zoom_by(1.25, cx),
                "-" => self.zoom_by(0.8, cx),
                "0" => self.zoom_fit(cx),
                _ if self.relations && text.eq_ignore_ascii_case(Self::RELATIONS) => self.toggle_relations(cx),
                _ if self.relations => {
                    let relation = Relation::ALL
                        .iter()
                        .find(|r| text.chars().next().is_some_and(|c| c.eq_ignore_ascii_case(&r.key())));
                    match relation {
                        Some(relation) => self.choose_relation(*relation, cx),
                        None if text.eq_ignore_ascii_case(Self::NARY) => self.set_tool(Tool::Shape(Form::Branch), cx),
                        None => {
                            self.relations = false;
                            if let Some((tool, ..)) = TOOLS.iter().find(|(_, _, key)| key.eq_ignore_ascii_case(text)) {
                                self.set_tool(*tool, cx);
                            }
                        }
                    }
                    cx.notify();
                }
                _ if text.eq_ignore_ascii_case(Self::RELATIONS) => self.toggle_relations(cx),
                _ if text.eq_ignore_ascii_case(Self::LIBRARY) => self.toggle_library(cx),
                _ if !self.selected.is_empty() && matches!(text.as_bytes(), [b'1'..=b'6']) => {
                    let color = text.as_bytes()[0] - b'1';
                    self.style(cx, move |shape, link| {
                        if let Some(shape) = shape {
                            shape.color = color;
                        }
                        if let Some(link) = link {
                            link.color = color;
                        }
                    })
                }
                _ => {
                    if let Some((tool, ..)) = TOOLS.iter().find(|(_, _, key)| key.eq_ignore_ascii_case(text)) {
                        self.set_tool(*tool, cx);
                    }
                }
            }
            return;
        };
        writing.field.insert(text);
        self.wrote(cx);
    }

    pub(super) fn vertical(&mut self, down: bool, select: bool, cx: &mut Context<Self>) {
        let Some(writing) = &mut self.editing else { return };
        let at = writing.field.cursor();
        let Some(i) = self.rows.iter().rposition(|r| r.start <= at) else { return };
        let x = self.rows[i].x(at.min(self.rows[i].end()));
        let to = match if down { self.rows.get(i + 1) } else { i.checked_sub(1).map(|i| &self.rows[i]) } {
            Some(row) => row.start + row.shaped.closest_index_for_x(x - row.origin.x),
            None if down => writing.field.text.len(),
            None => 0,
        };
        if select {
            writing.field.extend(to)
        } else {
            writing.field.place(to)
        }
        cx.notify();
    }

    pub(super) fn erase(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(query) = &mut self.library {
            query.pop();
            self.reset_cursor();
            return cx.notify();
        }
        if let Some(writing) = &mut self.editing {
            writing.field.delete(if forward { To::Right } else { To::Left });
            return self.wrote(cx);
        }
        if !self.selected.is_empty() {
            self.remember();
            self.diagram.remove(&std::mem::take(&mut self.selected));
            self.changed(cx);
        }
    }

    pub(super) fn nudge(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        if self.menu_open() {
            if dy != 0. {
                self.walk(dy as isize, cx);
                self.show_cursor();
            }
            return;
        }
        if let Some(writing) = &mut self.editing {
            if dx != 0. {
                writing.field.go(if dx > 0. { To::Right } else { To::Left }, false);
                cx.notify();
            } else if dy != 0. {
                self.vertical(dy > 0., false, cx);
            }
        } else if !self.selected.is_empty() {
            self.remember();
            self.shift(dx * diagram::GRID, dy * diagram::GRID);
            self.changed(cx);
        }
    }

    pub(super) fn shift(&mut self, dx: f32, dy: f32) {
        let moved = |end: &mut End| {
            if let End::Point(x, y) = end {
                (*x, *y) = (*x + dx, *y + dy);
            }
        };
        let mut shapes: Vec<u32> = Vec::new();
        for &id in &self.selected {
            if self.diagram.shape(id).is_some() {
                shapes.push(id);
                shapes.extend(self.diagram.descendants(id));
            }
        }
        shapes.sort_unstable();
        shapes.dedup();
        for id in shapes {
            if let Some(shape) = self.diagram.shape_mut(id) {
                (shape.x, shape.y) = (shape.x + dx, shape.y + dy);
            }
        }
        for &id in &self.selected {
            if let Some(link) = self.diagram.link_mut(id) {
                moved(&mut link.from);
                moved(&mut link.to);
            }
        }
    }

    pub fn self_link(&mut self, cx: &mut Context<Self>) {
        let [id] = self.selected[..] else { return };
        if self.diagram.shape(id).is_none() {
            return;
        }
        self.remember();
        let link = self.diagram.add_link(End::Shape(id), End::Shape(id), diagram::Head::Arrow, Route::Elbow);
        self.slot = Slot::Middle;
        self.begin(link);
        self.selected = vec![link];
        self.changed(cx);
    }

    pub fn toggle_numbers(&mut self, cx: &mut Context<Self>) {
        self.remember();
        self.diagram.numbered = !self.diagram.numbered;
        self.changed(cx);
    }

    pub fn fit_container(&mut self, cx: &mut Context<Self>) {
        if let [id] = self.selected[..] {
            self.remember();
            self.diagram.fit(id);
            self.changed(cx);
        }
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        if let Some(writing) = &mut self.editing {
            writing.field.select_all();
            return cx.notify();
        }
        self.selected =
            self.diagram.shapes.iter().map(|s| s.id).chain(self.diagram.links.iter().map(|l| l.id)).collect();
        cx.notify();
    }

    pub(super) fn reverse(&mut self, cx: &mut Context<Self>) {
        let links: Vec<u32> = self.selected.iter().copied().filter(|id| self.diagram.link(*id).is_some()).collect();
        self.remember();
        let turned = links.iter().fold(false, |any, id| self.diagram.reverse(*id) | any);
        if turned {
            self.changed(cx);
        } else {
            self.history.cancel();
        }
    }

    pub(super) fn set_route(&mut self, route: Route, cx: &mut Context<Self>) {
        self.route = route;
        self.style(cx, move |_, link| {
            if let Some(link) = link {
                link.route = route;
            }
        });
    }

    pub(super) fn text_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.remember();
        let p = self.world(at);
        let id = self.diagram.add_shape(Form::Text, diagram::snap(p.0), diagram::snap(p.1), 80., diagram::LINE);
        self.begin(id);
        self.selected = vec![id];
        self.changed(cx);
    }

    pub(super) fn style(
        &mut self,
        cx: &mut Context<Self>,
        set: impl Fn(Option<&mut diagram::Shape>, Option<&mut diagram::Link>),
    ) {
        self.remember();
        for id in self.selected.clone() {
            if self.diagram.shape(id).is_some() {
                set(self.diagram.shape_mut(id), None);
            } else {
                set(None, self.diagram.link_mut(id));
            }
        }
        self.changed(cx);
    }
}
