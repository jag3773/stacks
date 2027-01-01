use super::*;

impl Diagram {
    pub fn children(&self, id: u32) -> Vec<u32> {
        self.shapes.iter().filter(|s| s.parent == Some(id)).map(|s| s.id).collect()
    }

    pub fn descendants(&self, id: u32) -> Vec<u32> {
        let mut found = Vec::new();
        let mut frontier = vec![id];
        while let Some(at) = frontier.pop() {
            for child in self.children(at) {
                if child != id && !found.contains(&child) {
                    found.push(child);
                    frontier.push(child);
                }
            }
        }
        found
    }

    pub fn within(&self, id: u32, ancestor: u32) -> bool {
        let mut at = Some(id);
        for _ in 0..=self.shapes.len() {
            match at {
                Some(now) if now == ancestor => return true,
                Some(now) => at = self.shape(now).and_then(|s| s.parent),
                None => return false,
            }
        }
        false
    }

    fn container_at(&self, x: f32, y: f32, except: &[u32]) -> Option<u32> {
        self.shapes.iter().rev().find(|s| s.form.holds() && s.contains(x, y) && !except.contains(&s.id)).map(|s| s.id)
    }

    pub fn set_parent(&mut self, id: u32, parent: Option<u32>) -> bool {
        let Some(current) = self.shape(id).map(|s| s.parent) else { return false };
        if current == parent || parent.is_some_and(|p| self.shape(p).is_none() || self.within(p, id)) {
            return false;
        }
        if let Some(shape) = self.shape_mut(id) {
            shape.parent = parent;
        }
        if parent.is_some() {
            let mut family = self.descendants(id);
            family.push(id);
            let (moved, kept): (Vec<Shape>, Vec<Shape>) =
                std::mem::take(&mut self.shapes).into_iter().partition(|s| family.contains(&s.id));
            self.shapes = kept.into_iter().chain(moved).collect();
        }
        true
    }

    pub fn adopt(&mut self, ids: &[u32]) -> bool {
        let roots: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|id| {
                self.shape(*id).is_some()
                    && !ids.iter().any(|other| {
                        other != id && self.shape(*id).and_then(|s| s.parent).is_some_and(|p| self.within(p, *other))
                    })
            })
            .collect();
        let mut changed = false;
        for id in roots {
            if self.shape(id).is_some_and(|s| s.form == Form::Pin) {
                changed |= self.seat(id);
                continue;
            }
            let Some((cx, cy)) = self.shape(id).map(Shape::center) else { continue };
            let mut except = self.descendants(id);
            except.push(id);
            let holder = self.container_at(cx, cy, &except);
            changed |= self.set_parent(id, holder);
        }
        changed
    }

    pub fn gather(&mut self, id: u32) -> bool {
        let Some(c) = self.shape(id).cloned().filter(|s| s.form.holds()) else { return false };
        let inside = |s: &Shape| s.x >= c.x && s.y >= c.y && s.x + s.w <= c.x + c.w && s.y + s.h <= c.y + c.h;
        let taken: Vec<u32> =
            self.shapes.iter().filter(|s| s.id != id && s.parent == c.parent && inside(s)).map(|s| s.id).collect();
        let mut changed = false;
        for s in taken {
            changed |= self.set_parent(s, Some(id));
        }
        changed
    }

    pub fn seat(&mut self, id: u32) -> bool {
        let Some(pin) = self.shape(id).cloned() else { return false };
        let (cx, cy) = pin.center();
        let reach = |s: &Shape| {
            let inside = (s.x..=s.x + s.w).contains(&cx) && (s.y..=s.y + s.h).contains(&cy);
            if inside {
                (cx - s.x).min(s.x + s.w - cx).min(cy - s.y).min(s.y + s.h - cy)
            } else {
                (s.x - cx).max(cx - s.x - s.w).max(0.).hypot((s.y - cy).max(cy - s.y - s.h).max(0.))
            }
        };
        let mut except = self.descendants(id);
        except.push(id);
        let holder = self
            .shapes
            .iter()
            .rev()
            .filter(|s| s.form != Form::Pin && s.form != Form::Text && !except.contains(&s.id) && reach(s) <= PIN)
            .min_by(|a, b| reach(a).total_cmp(&reach(b)))
            .map(|s| s.id);
        let changed = self.set_parent(id, holder);
        holder.is_some_and(|h| self.snap_to(id, h)) || changed
    }

    fn snap_to(&mut self, id: u32, holder: u32) -> bool {
        let (Some(h), Some(pin)) = (self.shape(holder).cloned(), self.shape(id).cloned()) else { return false };
        let (cx, cy) = pin.center();
        let (px, py) = (cx.clamp(h.x, h.x + h.w), cy.clamp(h.y, h.y + h.h));
        let sides = [
            (px - h.x, (h.x, py)),
            (h.x + h.w - px, (h.x + h.w, py)),
            (py - h.y, (px, h.y)),
            (h.y + h.h - py, (px, h.y + h.h)),
        ];
        let (x, y) = sides.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or((px, py), |(_, at)| at);
        let Some(shape) = self.shape_mut(id) else { return false };
        let (x, y) = (x - shape.w / 2., y - shape.h / 2.);
        let moved = (shape.x, shape.y) != (x, y);
        (shape.x, shape.y) = (x, y);
        moved
    }

    pub(super) fn pin_lines<'a>(&self, shape: &'a Shape) -> Vec<TextLine<'a>> {
        let (cx, cy) = shape.center();
        let lines: Vec<&str> = shape.text.split('\n').collect();
        let tall = LINE * lines.len() as f32;
        let wide = lines.iter().map(|l| Diagram::guess_width(l)).fold(0., f32::max);
        let side = shape.parent.and_then(|p| self.shape(p)).map_or(3, |h| {
            let near = [h.x + h.w - cx, cx - h.x, cy - h.y, h.y + h.h - cy];
            (0..4).min_by(|a, b| near[*a].total_cmp(&near[*b])).unwrap_or(3)
        });
        let (x, y, centered) = match side {
            0 => (shape.x + shape.w + 2., shape.y - tall, false),
            1 => (shape.x - 2. - wide, shape.y - tall, false),
            2 => (cx, shape.y - 2. - tall, true),
            _ => (cx, shape.y + shape.h + 4., true),
        };
        lines
            .into_iter()
            .enumerate()
            .map(|(index, text)| TextLine { x, y: y + LINE * index as f32, text, centered, bold: false, index })
            .collect()
    }

    pub fn seat_pins(&mut self) {
        let pins: Vec<(u32, u32)> =
            self.shapes.iter().filter(|s| s.form == Form::Pin).filter_map(|s| Some((s.id, s.parent?))).collect();
        for (id, holder) in pins {
            self.snap_to(id, holder);
        }
    }

    pub fn fit(&mut self, id: u32) {
        let inside: Vec<&Shape> = self.descendants(id).into_iter().filter_map(|d| self.shape(d)).collect();
        let Some(form) = self.shape(id).map(|s| (s.form, s.text.lines().count().max(1))) else { return };
        if inside.is_empty() {
            return;
        }
        let (x0, y0) =
            (inside.iter().map(|s| s.x).fold(f32::MAX, f32::min), inside.iter().map(|s| s.y).fold(f32::MAX, f32::min));
        let (x1, y1) = (
            inside.iter().map(|s| s.x + s.w).fold(f32::MIN, f32::max),
            inside.iter().map(|s| s.y + s.h).fold(f32::MIN, f32::max),
        );
        let top = match form.0 {
            Form::Row => 20.,
            Form::Node => DEPTH + 6. + LINE * form.1 as f32 + 12.,
            Form::Package => 18. + 16.,
            f if f.header().is_some() => LANE + 16.,
            _ => 6. + LINE * form.1 as f32 + 12.,
        };
        let grid = |v: f32, up: bool| if up { (v / GRID).ceil() * GRID } else { (v / GRID).floor() * GRID };
        let (side, behind) = match form.0 {
            Form::Row => (ROW + 20., 20.),
            Form::Node => (20., 20. + DEPTH),
            _ => (20., 20.),
        };
        let (left, above, right, below) =
            (grid(x0 - side, false), grid(y0 - top, false), grid(x1 + behind, true), grid(y1 + 20., true));
        if let Some(shape) = self.shape_mut(id) {
            (shape.x, shape.y, shape.w, shape.h) = (left, above, right - left, below - above);
        }
    }

    pub(super) fn arrange(&mut self) {
        for i in 0..self.shapes.len() {
            let id = self.shapes[i].id;
            let held = self.shapes[i].parent;
            if held.is_some_and(|p| self.shape(p).is_none() || self.within(p, id)) {
                self.shapes[i].parent = None;
            }
        }
        for _ in 0..self.shapes.len() {
            let late = (0..self.shapes.len()).find_map(|i| {
                let p = self.shapes[i].parent?;
                let at = self.shapes.iter().position(|s| s.id == p)?;
                (at > i).then_some((at, i))
            });
            match late {
                Some((from, to)) => {
                    let holder = self.shapes.remove(from);
                    self.shapes.insert(to, holder);
                }
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_drawn_around_shapes_takes_them_in() {
        let mut d = Diagram::default();
        let inner = d.add_shape(Form::Rect, 200., 200., 200., 100.);
        let across = d.add_shape(Form::Rect, 700., 100., 200., 100.);
        let link = d.add_link(End::Point(50., 500.), End::Point(750., 500.), Head::None, Route::Straight);
        let frame = d.add_shape(Form::Frame, 0., 0., 800., 600.);
        d.adopt(&[frame]);
        assert_eq!((d.shape(inner).unwrap().parent, d.shapes.last().unwrap().id), (None, frame));
        assert!(d.gather(frame));
        assert_eq!((d.shape(inner).unwrap().parent, d.shape(across).unwrap().parent), (Some(frame), None));
        assert_eq!(d.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), vec![across, frame, inner]);
        assert_eq!((d.hit(300., 250., 7.), d.hit(400., 500., 7.)), (Some(inner), Some(link)));
        assert!(!d.gather(frame));
        let mut e = Diagram::default();
        let inner = e.add_shape(Form::Rect, 200., 200., 200., 100.);
        let frame = e.add_shape(Form::Frame, 0., 0., 800., 600.);
        assert!(e.adopt(&[inner]) && e.shape(inner).unwrap().parent == Some(frame));
        let plain = e.add_shape(Form::Rect, 100., 100., 400., 400.);
        assert!(!e.gather(plain));
    }

    #[test]
    fn a_frame_drawn_inside_a_package_takes_only_its_neighbours() {
        let mut d = Diagram::default();
        let pack = d.add_shape(Form::Package, 0., 0., 1000., 1000.);
        let (a, b) = (d.add_shape(Form::Rect, 100., 100., 50., 50.), d.add_shape(Form::Rect, 600., 600., 50., 50.));
        d.adopt(&[a, b]);
        let frame = d.add_shape(Form::Frame, 50., 50., 300., 300.);
        d.adopt(&[frame]);
        assert!(d.gather(frame));
        assert_eq!(
            (d.shape(frame).unwrap().parent, d.shape(a).unwrap().parent, d.shape(b).unwrap().parent),
            (Some(pack), Some(frame), Some(pack))
        );
        let outer = d.add_shape(Form::Frame, -10., -10., 1100., 1100.);
        assert!(d.gather(outer));
        assert_eq!((d.shape(pack).unwrap().parent, d.shape(a).unwrap().parent), (Some(outer), Some(frame)));
        assert_eq!(d.descendants(outer).len(), 4);
    }

    fn sample() -> (Diagram, [u32; 5]) {
        let mut d = Diagram::default();
        let pack = d.add_shape(Form::Package, 0., 0., 300., 200.);
        let a = d.add_shape(Form::Rect, 20., 40., 100., 60.);
        let b = d.add_shape(Form::Rect, 160., 40., 100., 60.);
        let frame = d.add_shape(Form::Frame, 400., 0., 200., 200.);
        let note = d.add_shape(Form::Note, 700., 0., 60., 40.);
        for id in [a, b] {
            assert!(d.set_parent(id, Some(pack)));
        }
        (d, [pack, a, b, frame, note])
    }

    #[test]
    fn holders_come_first_and_loops_are_refused() {
        let (mut d, [pack, a, b, frame, _]) = sample();
        assert_eq!((d.children(pack), d.descendants(pack)), (vec![a, b], vec![a, b]));
        assert!(d.set_parent(frame, Some(pack)) && d.set_parent(a, Some(frame)));
        assert_eq!(d.descendants(pack).len(), 3);
        assert!(d.within(a, pack) && d.within(a, a) && !d.within(pack, a));
        let at = |d: &Diagram, id: u32| d.shapes.iter().position(|s| s.id == id).unwrap();
        assert!(at(&d, pack) < at(&d, frame) && at(&d, frame) < at(&d, a));
        assert!(
            !d.set_parent(pack, Some(a))
                && !d.set_parent(pack, Some(pack))
                && !d.set_parent(a, Some(frame))
                && !d.set_parent(a, Some(999))
        );
        assert!(d.set_parent(a, None) && d.shape(a).unwrap().parent.is_none());
        let _ = b;
    }

    #[test]
    fn follows_the_pointer_and_leaves_where_it_is_dropped() {
        let (mut d, [pack, a, _, frame, note]) = sample();
        assert_eq!(
            (
                d.container_at(50., 50., &[]),
                d.container_at(450., 50., &[]),
                d.container_at(700., 20., &[]),
                d.container_at(50., 50., &[pack])
            ),
            (Some(pack), Some(frame), None, None)
        );
        d.shape_mut(note).unwrap().x = 450.;
        assert!(d.adopt(&[note]) && d.shape(note).unwrap().parent == Some(frame));
        assert!(!d.adopt(&[note]));
        d.shape_mut(note).unwrap().x = 800.;
        assert!(d.adopt(&[note]) && d.shape(note).unwrap().parent.is_none());
        d.shape_mut(a).unwrap().x = 420.;
        assert!(d.adopt(&[a]) && d.shape(a).unwrap().parent == Some(frame));
        let b = d.children(pack)[0];
        d.shape_mut(pack).unwrap().x = 1000.;
        d.shape_mut(b).unwrap().x += 1000.;
        assert!(!d.adopt(&[pack, b]) && d.shape(b).unwrap().parent == Some(pack));
        d.shape_mut(pack).unwrap().x = 420.;
        assert!(d.adopt(&[pack]) && d.shape(pack).unwrap().parent == Some(frame));
        assert!(d.container_at(430., 10., &[]).is_some());
    }

    #[test]
    fn copies_and_removes_what_a_holder_holds() {
        let (mut d, [pack, a, b, frame, _]) = sample();
        let inside = d.add_link(End::Shape(a), End::Shape(b), Head::Arrow, Route::Straight);
        let across = d.add_link(End::Shape(a), End::Shape(frame), Head::Arrow, Route::Straight);
        let made = d.duplicate(&[pack], 20.);
        assert_eq!((made.len(), d.shapes.len(), d.links.len()), (4, 8, 3));
        let copy = d.shape(made[0]).unwrap().clone();
        assert_eq!((copy.form, copy.x, copy.parent), (Form::Package, 20., None));
        assert!(made[1..3].iter().all(|id| d.shape(*id).unwrap().parent == Some(copy.id)));
        let held = d.links.iter().find(|l| l.id == made[3]).unwrap();
        assert_eq!((held.from, held.to), (End::Shape(made[1]), End::Shape(made[2])));
        let one = d.duplicate(&[a], 20.);
        assert_eq!(d.shape(one[0]).unwrap().parent, Some(pack));
        d.remove(&[pack]);
        assert!(d.shape(a).is_none() && d.shape(b).is_none() && d.shape(one[0]).is_none());
        assert!(d.link(inside).is_none() && d.link(across).is_none());
        assert!(d.shape(frame).is_some() && d.shape(copy.id).is_some());
    }

    #[test]
    fn fits_around_what_it_holds() {
        let (mut d, [pack, ..]) = sample();
        d.fit(pack);
        let p = d.shape(pack).unwrap();
        assert_eq!((p.x, p.y, p.w, p.h), (0., 0., 280., 120.));
        let before = d.shape(pack).unwrap().clone();
        let frame = d.shapes.iter().find(|s| s.form == Form::Frame).unwrap().id;
        d.fit(frame);
        assert_eq!(d.shape(pack).unwrap(), &before);
        assert_eq!(d.shape(frame).unwrap().w, 200.);
    }

    #[test]
    fn a_damaged_file_is_put_in_order() {
        let mut d = Diagram::default();
        let (a, b, c, e) = (
            d.add_shape(Form::Rect, 0., 0., 10., 10.),
            d.add_shape(Form::Package, 0., 0., 10., 10.),
            d.add_shape(Form::Frame, 0., 0., 10., 10.),
            d.add_shape(Form::Frame, 0., 0., 10., 10.),
        );
        d.shape_mut(a).unwrap().parent = Some(b);
        d.shape_mut(b).unwrap().parent = Some(99);
        d.shape_mut(c).unwrap().parent = Some(e);
        d.shape_mut(e).unwrap().parent = Some(c);
        d.arrange();
        let at = |id: u32| d.shapes.iter().position(|s| s.id == id).unwrap();
        assert!(at(b) < at(a) && d.shape(b).unwrap().parent.is_none());
        assert!(d.shape(c).unwrap().parent.is_none() || d.shape(e).unwrap().parent.is_none());
        assert_eq!(d.shapes.len(), 4);
        assert!(d.descendants(c).len() <= 1);
    }

    #[test]
    fn a_pin_sits_on_the_border_of_the_shape_it_is_let_go_on() {
        let mut d = Diagram::blank();
        let action = d.add_shape(Form::Round, 100., 100., 160., 50.);
        let pin = d.add_shape(Form::Pin, 0., 0., PIN, PIN);
        let at = |d: &mut Diagram, x: f32, y: f32| {
            let shape = d.shape_mut(pin).unwrap();
            (shape.x, shape.y) = (x - PIN / 2., y - PIN / 2.);
        };
        let centre = |d: &Diagram| d.shape(pin).unwrap().center();
        for (x, y) in [(255., 120.), (265., 120.), (260., 120.)] {
            at(&mut d, x, y);
            d.adopt(&[pin]);
            assert_eq!((d.shape(pin).unwrap().parent, centre(&d)), (Some(action), (260., 120.)), "{x} {y}");
        }
        for ((x, y), want) in [
            ((180., 98.), (180., 100.)),
            ((180., 152.), (180., 150.)),
            ((102., 125.), (100., 125.)),
            ((100., 100.), (100., 100.)),
            ((258., 148.), (260., 148.)),
        ] {
            at(&mut d, x, y);
            d.adopt(&[pin]);
            assert_eq!((d.shape(pin).unwrap().parent, centre(&d)), (Some(action), want), "{x} {y}");
        }
        for (x, y) in [(180., 125.), (400., 400.), (180., 60.)] {
            at(&mut d, x, y);
            d.adopt(&[pin]);
            assert_eq!((d.shape(pin).unwrap().parent, centre(&d)), (None, (x, y)), "{x} {y}");
        }
        at(&mut d, 260., 120.);
        d.adopt(&[pin]);
        assert!(d.descendants(action) == [pin]);
        d.shape_mut(action).unwrap().w = 100.;
        d.seat_pins();
        assert_eq!(centre(&d), (200., 120.));
        d.shape_mut(action).unwrap().h = 4.;
        d.seat_pins();
        let c = centre(&d);
        assert!(c.0 >= 100. && c.0 <= 200. && c.1 >= 100. && c.1 <= 104., "{c:?}");
        let other = d.add_shape(Form::Pin, 0., 0., PIN, PIN);
        d.shape_mut(action).unwrap().w = 0.;
        d.shape_mut(action).unwrap().h = 0.;
        d.seat_pins();
        d.shape_mut(other).unwrap().x = 100. - PIN / 2.;
        d.shape_mut(other).unwrap().y = 100. - PIN / 2.;
        d.adopt(&[other]);
        assert!(d.shape(other).unwrap().center().0.is_finite());
        let arrow = d.add_link(End::Shape(pin), End::Shape(other), Head::Arrow, Route::Straight);
        d.remove(&[action]);
        assert!(d.shape(pin).is_none() && d.link(arrow).is_none());
    }

    #[test]
    fn the_name_of_a_pin_is_outside_the_border_it_sits_on() {
        let mut d = Diagram::blank();
        let action = d.add_shape(Form::Round, 100., 100., 160., 50.);
        let pin = d.add_shape(Form::Pin, 0., 0., PIN, PIN);
        d.shape_mut(pin).unwrap().text = "order".into();
        for ((x, y), side) in
            [((260., 125.), "right"), ((100., 125.), "left"), ((180., 100.), "top"), ((180., 150.), "bottom")]
        {
            let shape = d.shape_mut(pin).unwrap();
            (shape.x, shape.y) = (x - PIN / 2., y - PIN / 2.);
            d.adopt(&[pin]);
            let pin_shape = d.shape(pin).unwrap();
            let (lines, _) = d.lines(pin_shape);
            let (cy, line) = (pin_shape.center().1, &lines[0]);
            let outside = match side {
                "right" => line.x > 260. && line.y + LINE <= cy + 1.,
                "left" => line.x + Diagram::guess_width("order") < 100. && line.y + LINE <= cy + 1.,
                "top" => line.y + LINE <= 100.,
                _ => line.y >= 150.,
            };
            assert!(outside, "{side}: {line:?}");
        }
        let _ = action;
    }

    #[test]
    fn a_row_holds_shapes_to_the_right_of_its_header() {
        let mut d = Diagram::blank();
        let row = d.add_shape(Form::Row, 0., 0., 500., 120.);
        d.shape_mut(row).unwrap().text = "Customer".into();
        let a = d.add_shape(Form::Round, 200., 30., 100., 50.);
        d.adopt(&[a]);
        assert_eq!(d.shape(a).unwrap().parent, Some(row));
        let (lines, _) = d.lines(d.shape(row).unwrap());
        assert_eq!((lines[0].centered, lines[0].x, lines[0].y + LINE / 2.), (true, ROW / 2., 60.));
        for name in
            ["", "Département des commandes internationales", &"x".repeat(300), "日本語日本語日本語日本語", "😀"]
        {
            d.shape_mut(row).unwrap().text = name.to_string();
            let shape = d.shape(row).unwrap();
            let (lines, _) = d.lines(shape);
            let line = &lines[0];
            assert!(line.x >= shape.x && (line.centered || line.x == shape.x + 6.), "{name:?}: {line:?}");
        }
        d.shape_mut(row).unwrap().text = "Customer".into();
        d.fit(row);
        let r = d.shape(row).unwrap();
        assert_eq!((r.x, r.y, r.w, r.h), (80., 10., 240., 90.));
    }

    #[test]
    fn a_node_holds_what_runs_on_it_and_fits_around_it() {
        let mut d = Diagram::blank();
        let node = d.add_shape(Form::Node, 0., 0., 300., 200.);
        d.shape_mut(node).unwrap().text = "«device»\nServer".into();
        let artifact = d.add_shape(Form::Rect, 100., 100., 100., 50.);
        d.adopt(&[artifact]);
        assert_eq!(d.shape(artifact).unwrap().parent, Some(node));
        let (lines, _) = d.lines(d.shape(node).unwrap());
        assert_eq!((lines[0].x, lines[0].y, lines[1].y), (8., 18., 36.));
        d.fit(node);
        let n = d.shape(node).unwrap();
        assert_eq!((n.x, n.y, n.w, n.h), (80., 30., 160., 140.), "{n:?}");
        for (w, h) in [(0., 0.), (5., 5.), (12., 200.), (200., 12.)] {
            let shape = Shape {
                id: 9,
                form: Form::Node,
                x: 10.,
                y: 10.,
                w,
                h,
                text: String::new(),
                color: 0,
                fill: false,
                dashed: false,
                parent: None,
                operand: 0,
            };
            let ok = |c: &Cmd| match *c {
                Cmd::Move(x, y) | Cmd::Line(x, y) => x >= 9.99 && x <= 10.01 + w && y >= 9.99 && y <= 10.01 + h,
                _ => true,
            };
            assert!(shape.outline().iter().flatten().all(ok), "{w}x{h}");
        }
    }
}
