//! A shape: its outline, its lines of text, where arrows meet it; and the heads of the arrows.

use super::*;

pub(super) fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Cmd> {
    // Four Bézier arcs: the usual circle approximation.
    let (kx, ky) = (rx * 0.5523, ry * 0.5523);
    vec![
        Cmd::Move(cx + rx, cy),
        Cmd::Curve(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        Cmd::Curve(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        Cmd::Curve(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        Cmd::Curve(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        Cmd::Close,
    ]
}

pub(super) fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<Cmd> {
    let (r, k) = (r.min(w / 2.).min(h / 2.), 0.4477);
    let (x1, y1) = (x + w, y + h);
    vec![
        Cmd::Move(x + r, y),
        Cmd::Line(x1 - r, y),
        Cmd::Curve(x1 - r * k, y, x1, y + r * k, x1, y + r),
        Cmd::Line(x1, y1 - r),
        Cmd::Curve(x1, y1 - r * k, x1 - r * k, y1, x1 - r, y1),
        Cmd::Line(x + r, y1),
        Cmd::Curve(x + r * k, y1, x, y1 - r * k, x, y1 - r),
        Cmd::Line(x, y + r),
        Cmd::Curve(x, y + r * k, x + r * k, y, x + r, y),
        Cmd::Close,
    ]
}

impl Shape {
    /// The paths of the outline that are always dashed: the line of a lifeline.
    pub fn dashed_paths(&self) -> &'static [usize] {
        match self.form {
            Form::Lifeline => &[1],
            _ => &[],
        }
    }

    /// The paths of the outline that are filled solid, in the stroke's color: a dot, a bar, the dot of a final state.
    pub fn solid(&self) -> &'static [usize] {
        match self.form {
            Form::Dot | Form::Bar => &[0],
            Form::Final => &[1],
            _ => &[],
        }
    }

    /// Width of the tab of a package: what its name takes.
    pub(super) fn tab_width(&self) -> f32 {
        let name = self.text.lines().next().unwrap_or("");
        // Never wider than the package, whatever its size: it is a point while it is being drawn.
        let room = self.w.max(1.);
        // The name is bold: a bit wider than the guess for plain text.
        (Diagram::guess_width(name) * 1.08 + 16.).max(48f32.min(room)).min(room)
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..=self.x + self.w).contains(&x) && (self.y..=self.y + self.h).contains(&y)
    }

    /// The text splits the box into compartments.
    /// (An ellipse only in a diagram that reads styles: a use case with its extension points.)
    pub(super) fn boxed(&self, rich: bool) -> bool {
        let form = matches!(self.form, Form::Rect | Form::Round) || (rich && self.form == Form::Ellipse);
        form && self.text.lines().any(|l| l.trim() == RULE)
    }

    /// Where a separator at height `y` starts and ends: the whole width, or the chord of an ellipse.
    pub fn rule_span(&self, y: f32) -> (f32, f32) {
        if self.form != Form::Ellipse {
            return (self.x, self.x + self.w);
        }
        let (cx, cy) = self.center();
        let half = self.w / 2. * (1. - ((y - cy) / (self.h / 2.).max(1.)).powi(2)).max(0.).sqrt();
        (cx - half, cx + half)
    }

    /// Paths of the shape. The first is its body, which can take a
    /// fill; the next ones are only strokes.
    pub fn outline(&self) -> Vec<Vec<Cmd>> {
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        let (cx, cy) = self.center();
        match self.form {
            Form::Text => Vec::new(),
            Form::Rect => vec![rounded(x, y, w, h, 2.)],
            Form::Round => vec![rounded(x, y, w, h, 14.)],
            Form::Ellipse => vec![ellipse(cx, cy, w / 2., h / 2.)],
            Form::Diamond | Form::Branch => {
                vec![vec![Cmd::Move(cx, y), Cmd::Line(x + w, cy), Cmd::Line(cx, y + h), Cmd::Line(x, cy), Cmd::Close]]
            }
            Form::Cylinder => {
                let (rx, ry) = (w / 2., (h * 0.12).min(12.));
                let (kx, ky) = (rx * 0.5523, ry * 0.5523);
                let (top, bottom) = (y + ry, y + h - ry);
                vec![
                    vec![
                        Cmd::Move(x, top),
                        Cmd::Curve(x, top - ky, cx - kx, y, cx, y),
                        Cmd::Curve(cx + kx, y, x + w, top - ky, x + w, top),
                        Cmd::Line(x + w, bottom),
                        Cmd::Curve(x + w, bottom + ky, cx + kx, y + h, cx, y + h),
                        Cmd::Curve(cx - kx, y + h, x, bottom + ky, x, bottom),
                        Cmd::Close,
                    ],
                    // The front edge of the lid.
                    vec![
                        Cmd::Move(x, top),
                        Cmd::Curve(x, top + ky, cx - kx, top + ry, cx, top + ry),
                        Cmd::Curve(cx + kx, top + ry, x + w, top + ky, x + w, top),
                    ],
                ]
            }
            Form::Actor => {
                let r = (h * 0.14).min(w / 2.);
                let (neck, hip) = (y + 2. * r, y + h * 0.62);
                vec![
                    ellipse(cx, y + r, r, r),
                    vec![Cmd::Move(cx, neck), Cmd::Line(cx, hip)],
                    vec![Cmd::Move(x, y + h * 0.38), Cmd::Line(x + w, y + h * 0.38)],
                    vec![Cmd::Move(x, y + h), Cmd::Line(cx, hip), Cmd::Line(x + w, y + h)],
                ]
            }
            Form::Package => {
                let (tab, th) = (self.tab_width(), 18f32.min(h));
                vec![vec![
                    Cmd::Move(x, y),
                    Cmd::Line(x + tab, y),
                    Cmd::Line(x + tab, y + th),
                    Cmd::Line(x + w, y + th),
                    Cmd::Line(x + w, y + h),
                    Cmd::Line(x, y + h),
                    Cmd::Close,
                ]]
            }
            Form::Frame => vec![rounded(x, y, w, h, 2.)],
            Form::Dot => vec![ellipse(cx, cy, w / 2., h / 2.)],
            Form::Final => {
                vec![ellipse(cx, cy, w / 2., h / 2.), ellipse(cx, cy, (w / 2. - 4.).max(1.), (h / 2. - 4.).max(1.))]
            }
            Form::Terminate => {
                vec![vec![Cmd::Move(x, y), Cmd::Line(x + w, y + h), Cmd::Move(x + w, y), Cmd::Line(x, y + h)]]
            }
            Form::Bar => vec![vec![
                Cmd::Move(x, y),
                Cmd::Line(x + w, y),
                Cmd::Line(x + w, y + h),
                Cmd::Line(x, y + h),
                Cmd::Close,
            ]],
            Form::Exit => {
                let (dx, dy) = (w * 0.3, h * 0.3);
                vec![
                    ellipse(cx, cy, w / 2., h / 2.),
                    vec![
                        Cmd::Move(x + dx, y + dy),
                        Cmd::Line(x + w - dx, y + h - dy),
                        Cmd::Move(x + w - dx, y + dy),
                        Cmd::Line(x + dx, y + h - dy),
                    ],
                ]
            }
            Form::Composite => vec![rounded(x, y, w, h, 14.), vec![Cmd::Move(x, y + LANE), Cmd::Line(x + w, y + LANE)]],
            Form::Divider => vec![vec![Cmd::Move(x, cy), Cmd::Line(x + w, cy)]],
            Form::Fragment => {
                let tab = self.tab_width();
                vec![
                    rounded(x, y, w, h, 2.),
                    vec![
                        Cmd::Move(x, y),
                        Cmd::Line(x + tab, y),
                        Cmd::Line(x + tab, y + 11.),
                        Cmd::Line(x + tab - 9., y + 20.),
                        Cmd::Line(x, y + 20.),
                        Cmd::Close,
                    ],
                ]
            }
            Form::Behavior => {
                // The rake: a stem, a bar and three prongs, in the corner at the bottom right.
                let (rx, ry) = ((x + w - 22.).max(x), (y + h - 18.).max(y));
                vec![
                    rounded(x, y, w, h, 14.),
                    vec![
                        Cmd::Move(rx + 6., ry),
                        Cmd::Line(rx + 6., ry + 8.),
                        Cmd::Move(rx, ry + 8.),
                        Cmd::Line(rx + 12., ry + 8.),
                        Cmd::Move(rx, ry + 8.),
                        Cmd::Line(rx, ry + 14.),
                        Cmd::Move(rx + 6., ry + 8.),
                        Cmd::Line(rx + 6., ry + 14.),
                        Cmd::Move(rx + 12., ry + 8.),
                        Cmd::Line(rx + 12., ry + 14.),
                    ],
                ]
            }
            Form::Component => {
                // Its icon: a box with two small tabs on its left, in the top right corner.
                let (ix, iy) = ((x + w - 26.).max(x), y + 6.);
                vec![
                    rounded(x, y, w, h, 2.),
                    vec![
                        Cmd::Move(ix + 4., iy),
                        Cmd::Line(ix + 16., iy),
                        Cmd::Line(ix + 16., iy + 12.),
                        Cmd::Line(ix + 4., iy + 12.),
                        Cmd::Close,
                    ],
                    vec![
                        Cmd::Move(ix, iy + 2.),
                        Cmd::Line(ix + 8., iy + 2.),
                        Cmd::Line(ix + 8., iy + 5.),
                        Cmd::Line(ix, iy + 5.),
                        Cmd::Close,
                    ],
                    vec![
                        Cmd::Move(ix, iy + 7.),
                        Cmd::Line(ix + 8., iy + 7.),
                        Cmd::Line(ix + 8., iy + 10.),
                        Cmd::Line(ix, iy + 10.),
                        Cmd::Close,
                    ],
                ]
            }
            Form::Node => {
                // The front face, then the top and the right face behind it.
                let d = DEPTH.min(w / 3.).min(h / 3.);
                vec![
                    vec![
                        Cmd::Move(x, y + d),
                        Cmd::Line(x + w - d, y + d),
                        Cmd::Line(x + w - d, y + h),
                        Cmd::Line(x, y + h),
                        Cmd::Close,
                    ],
                    vec![Cmd::Move(x, y + d), Cmd::Line(x + d, y), Cmd::Line(x + w, y), Cmd::Line(x + w - d, y + d)],
                    vec![
                        Cmd::Move(x + w - d, y + h),
                        Cmd::Line(x + w, y + h - d),
                        Cmd::Line(x + w, y),
                        Cmd::Move(x + w - d, y + d),
                        Cmd::Line(x + w, y),
                    ],
                ]
            }
            Form::Pin => vec![vec![
                Cmd::Move(x, y),
                Cmd::Line(x + w, y),
                Cmd::Line(x + w, y + h),
                Cmd::Line(x, y + h),
                Cmd::Close,
            ]],
            Form::Row => {
                vec![rounded(x, y, w, h, 2.), vec![Cmd::Move(x + ROW.min(w), y), Cmd::Line(x + ROW.min(w), y + h)]]
            }
            Form::Lifeline => vec![
                rounded(x, y, w, sequence::HEAD.min(h), 2.),
                vec![Cmd::Move(cx, y + sequence::HEAD.min(h)), Cmd::Line(cx, y + h)],
            ],
            Form::Lane => vec![rounded(x, y, w, h, 2.), vec![Cmd::Move(x, y + LANE), Cmd::Line(x + w, y + LANE)]],
            Form::Note => {
                let fold = 12f32.min(w / 2.).min(h / 2.);
                vec![
                    vec![
                        Cmd::Move(x, y),
                        Cmd::Line(x + w - fold, y),
                        Cmd::Line(x + w, y + fold),
                        Cmd::Line(x + w, y + h),
                        Cmd::Line(x, y + h),
                        Cmd::Close,
                    ],
                    vec![Cmd::Move(x + w - fold, y), Cmd::Line(x + w - fold, y + fold), Cmd::Line(x + w, y + fold)],
                ]
            }
        }
    }

    /// Where each line of text is written, and the height of the separator strokes.
    /// A compartment box is written from the top, its first compartment
    /// centered and bold (the class name), the next ones left-aligned.
    #[cfg(test)]
    pub(super) fn text_lines(&self) -> (Vec<TextLine<'_>>, Vec<f32>) {
        self.text_lines_for(false)
    }

    /// `text_lines`, for a diagram that reads styles (`rich`) or not.
    pub(super) fn text_lines_for(&self, rich: bool) -> (Vec<TextLine<'_>>, Vec<f32>) {
        let (cx, cy) = self.center();
        let lines: Vec<&str> = self.text.split('\n').collect();
        let mut rules = Vec::new();
        if self.boxed(rich) {
            // An ellipse (a use case, with its extension points) has them all centered, as a block in the middle.
            let round = self.form == Form::Ellipse;
            let rule_lines = lines.iter().filter(|l| l.trim() == RULE).count() as f32;
            let block = (lines.len() as f32 - rule_lines) * LINE + rule_lines * 8.;
            let (mut y, mut first) = (if round { cy - block / 2. } else { self.y + 6. }, true);
            let mut out = Vec::new();
            for (index, text) in lines.into_iter().enumerate() {
                if text.trim() == RULE {
                    rules.push(y + 4.);
                    y += 8.;
                    first = false;
                } else {
                    let (x, centered) = if first || round { (cx, true) } else { (self.x + 8., false) };
                    out.push(TextLine { x, y, text, centered, bold: first && !round, index });
                    y += LINE;
                }
            }
            return (out, rules);
        }
        // The name of a lifeline is in its head.
        if self.form == Form::Lifeline {
            let head = sequence::HEAD.min(self.h);
            let top = self.y + (head - lines.len() as f32 * LINE) / 2.;
            let out = lines
                .into_iter()
                .enumerate()
                .map(|(index, text)| TextLine {
                    x: cx,
                    y: top + LINE * index as f32,
                    text,
                    centered: true,
                    bold: false,
                    index,
                })
                .collect();
            return (out, rules);
        }
        // What holds shapes has its title at the top: in the tab of a package, in the header of a lane.
        if self.form.holds() {
            let mut out = Vec::new();
            for (index, text) in lines.into_iter().enumerate() {
                let (x, y, centered) = match (self.form, index) {
                    (Form::Package, 0) => (self.x + 6., self.y + 1., false),
                    (Form::Package, i) => (self.x + 8., self.y + 22. + LINE * (i - 1) as f32, false),
                    // The name of a horizontal swimlane is in its header, on the left, in the middle of its height.
                    // ponytail: a name longer than the header is written from its left edge and runs into the row; wrap it if that is asked.
                    (Form::Row, 0) if Diagram::guess_width(text) * 1.08 > ROW.min(self.w) - 8. => {
                        (self.x + 6., cy - LINE / 2., false)
                    }
                    (Form::Row, 0) => (self.x + ROW.min(self.w) / 2., cy - LINE / 2., true),
                    (Form::Row, i) => (self.x + ROW.min(self.w) + 8., self.y + 6. + LINE * (i - 1) as f32, false),
                    // In the front face of a node, under its top.
                    (Form::Node, i) => {
                        (self.x + 8., self.y + DEPTH.min(self.w / 3.).min(self.h / 3.) + 6. + LINE * i as f32, false)
                    }
                    (f, 0) if f.header().is_some() => (cx, self.y + (LANE - LINE) / 2., true),
                    (f, i) if f.header().is_some() => (self.x + 8., self.y + LANE + 6. + LINE * (i - 1) as f32, false),
                    (_, i) => (self.x + 8., self.y + 6. + LINE * i as f32, false),
                };
                out.push(TextLine { x, y, text, centered, bold: index == 0, index });
            }
            return (out, rules);
        }
        let height = lines.len() as f32 * LINE;
        let (x, top, centered) = match self.form {
            Form::Text => (self.x, self.y, false),
            // Under the stick figure.
            f if f.label_below() => (cx, self.y + self.h + 4., true),
            _ => (cx, cy - height / 2., true),
        };
        let placed = lines.into_iter().enumerate();
        (
            placed
                .map(|(i, text)| TextLine { x, y: top + i as f32 * LINE, text, centered, bold: false, index: i })
                .collect(),
            rules,
        )
    }

    /// Arrow end for a point of the shape: in the middle, the attachment follows
    /// the other end; near an edge, it sticks to that edge, at the nearest quarter.
    pub fn hook(&self, x: f32, y: f32) -> End {
        let (fx, fy) = (((x - self.x) / self.w.max(1.)).clamp(0., 1.), ((y - self.y) / self.h.max(1.)).clamp(0., 1.));
        if (fx - 0.5).abs() < 0.25 && (fy - 0.5).abs() < 0.25 {
            return End::Shape(self.id);
        }
        let quarter = |v: f32| (v * 4.).round() / 4.;
        let edges = [
            (fx, (0., quarter(fy))),
            (1. - fx, (1., quarter(fy))),
            (fy, (quarter(fx), 0.)),
            (1. - fy, (quarter(fx), 1.)),
        ];
        let (_, (px, py)) = edges.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        End::Pin(self.id, px, py)
    }

    /// Attachment points offered around the shape.
    pub fn hooks(&self) -> Vec<(f32, f32)> {
        let quarters = [0., 0.25, 0.5, 0.75, 1.];
        let around = quarters.iter().flat_map(|&q| [(q, 0.), (q, 1.), (0., q), (1., q)]);
        around.map(|(fx, fy)| self.border((self.x + fx * self.w, self.y + fy * self.h))).collect()
    }

    /// Where a line parallel to side `out` (a unit direction), `spread` away from the middle, meets the
    /// outline: the arrow's way out when it shares the side with others. Never past the side's end.
    pub(super) fn border_beside(&self, out: (f32, f32), spread: f32) -> (f32, f32) {
        let (cx, cy) = self.center();
        let (a, b) = ((self.w / 2.).max(1.), (self.h / 2.).max(1.));
        // Along the exit's axis: `depth` is the half size there, `wide` the half size across.
        let (depth, wide) = if out.0 != 0. { (a, b) } else { (b, a) };
        let off = spread.clamp(-(wide - 6.).max(0.), (wide - 6.).max(0.));
        let reach = match self.form {
            Form::Ellipse | Form::Dot | Form::Final | Form::Terminate | Form::Exit => {
                depth * (1. - (off / wide).powi(2)).max(0.).sqrt()
            }
            Form::Diamond | Form::Branch => depth * (1. - off.abs() / wide).max(0.),
            _ => depth,
        };
        if out.0 != 0. { (cx + out.0 * reach, cy + off) } else { (cx + off, cy + out.1 * reach) }
    }

    /// Point of the outline on the ray from the center toward `toward`.
    pub fn border(&self, toward: (f32, f32)) -> (f32, f32) {
        let (cx, cy) = self.center();
        let (dx, dy) = (toward.0 - cx, toward.1 - cy);
        let (a, b) = ((self.w / 2.).max(1.), (self.h / 2.).max(1.));
        let reach = match self.form {
            Form::Ellipse | Form::Dot | Form::Final | Form::Terminate | Form::Exit => {
                ((dx / a).powi(2) + (dy / b).powi(2)).sqrt()
            }
            Form::Diamond | Form::Branch => dx.abs() / a + dy.abs() / b,
            _ => (dx.abs() / a).max(dy.abs() / b),
        };
        if reach < 1e-6 { (cx, cy) } else { (cx + dx / reach, cy + dy / reach) }
    }
}

/// How far a head reaches along the stroke.
pub(super) fn head_reach(head: Head) -> f32 {
    match head {
        Head::None => 0.,
        Head::Arrow => 10.,
        Head::Triangle => 12.,
        Head::Diamond | Head::DiamondFull => 16.,
        Head::Cross => 0.,
        Head::Ball => 12.,
        Head::Socket => 8.,
        Head::TriangleFull => 12.,
        Head::Dot => 8.,
    }
}

/// Polygon of a head set at `tip`, for a stroke arriving in the
/// unit direction `u`: its points, whether it is closed, whether it is filled, and by
/// how much to shorten the stroke so it stops at its base.
pub fn head(head: Head, tip: (f32, f32), u: (f32, f32)) -> (Vec<(f32, f32)>, bool, bool, f32) {
    let n = (-u.1, u.0);
    let at = |back: f32, side: f32| (tip.0 - u.0 * back + n.0 * side, tip.1 - u.1 * back + n.1 * side);
    match head {
        Head::None => (Vec::new(), false, false, 0.),
        Head::Arrow => (vec![at(10., 5.), tip, at(10., -5.)], false, false, 0.),
        Head::Triangle => (vec![tip, at(12., 6.), at(12., -6.)], true, false, 12.),
        Head::Diamond => (vec![tip, at(8., 5.), at(16., 0.), at(8., -5.)], true, false, 16.),
        Head::DiamondFull => (vec![tip, at(8., 5.), at(16., 0.), at(8., -5.)], true, true, 16.),
        Head::TriangleFull => (vec![tip, at(12., 6.), at(12., -6.)], true, true, 12.),
        Head::Cross | Head::Ball | Head::Socket | Head::Dot => (Vec::new(), false, false, 0.),
    }
}

/// Path of a head set at `tip`, for a stroke arriving in the unit direction `u`: the path, whether
/// it is filled, and by how much to shorten the stroke so it stops at its base.
pub(super) fn head_path(kind: Head, tip: (f32, f32), u: (f32, f32)) -> (Vec<Cmd>, bool, f32) {
    let n = (-u.1, u.0);
    let at = |back: f32, side: f32| (tip.0 - u.0 * back + n.0 * side, tip.1 - u.1 * back + n.1 * side);
    // An arc of a circle of radius `r` around `c`, from angle `a0` to `a1` (0 = along the stroke, backwards).
    let arc = |c: (f32, f32), r: f32, a0: f32, a1: f32, steps: usize| -> Vec<(f32, f32)> {
        (0..=steps)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                (c.0 - u.0 * r * a.cos() + n.0 * r * a.sin(), c.1 - u.1 * r * a.cos() + n.1 * r * a.sin())
            })
            .collect()
    };
    let path = |points: &[(f32, f32)], close: bool| -> Vec<Cmd> {
        let mut path: Vec<Cmd> = points
            .iter()
            .enumerate()
            .map(|(i, p)| if i == 0 { Cmd::Move(p.0, p.1) } else { Cmd::Line(p.0, p.1) })
            .collect();
        if close {
            path.push(Cmd::Close);
        }
        path
    };
    match kind {
        Head::Cross => {
            let (a, b, c, d) = (at(3., 5.), at(13., -5.), at(3., -5.), at(13., 5.));
            (vec![Cmd::Move(a.0, a.1), Cmd::Line(b.0, b.1), Cmd::Move(c.0, c.1), Cmd::Line(d.0, d.1)], false, 0.)
        }
        // A circle touching the tip, the stroke stopping at its edge.
        Head::Ball => (path(&arc(at(6., 0.), 6., 0., std::f32::consts::TAU, 24), true), false, 12.),
        // A filled dot touching the tip.
        Head::Dot => (path(&arc(at(4., 0.), 4., 0., std::f32::consts::TAU, 16), true), true, 8.),
        // A half circle around the tip, its back toward the stroke's start: the stroke stops at its apex.
        Head::Socket => {
            (path(&arc(tip, 8., -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2, 12), false), false, 8.)
        }
        other => {
            let (points, closed, full, shorten) = head(other, tip, u);
            (path(&points, closed), full, shorten)
        }
    }
}
