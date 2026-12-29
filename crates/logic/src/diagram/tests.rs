//! Shapes, arrows and their file.

use super::*;

/// The text in the middle of an arrow is inside the drawing's frame: written right of a standing
/// stroke, a long one used to be cut by the file's edge and by the PNG export.
#[test]
fn the_frame_holds_the_text_of_a_standing_arrow() {
    let mut d = Diagram::default();
    let a = d.add_shape(Form::Rect, 0., 0., 80., 40.);
    let b = d.add_shape(Form::Rect, 0., 300., 80., 40.);
    let link = d.add_link(End::Shape(a), End::Shape(b), Head::Arrow, Route::Straight);
    let text = "reload() at the same place, cursor and scroll kept";
    d.link_mut(link).unwrap().text = text.into();
    let (_, _, right, _) = d.bounds().unwrap();
    assert!(right >= 40. + 6. + Diagram::guess_width(text) - 1., "{right}");
}

#[test]
fn round_trips_through_its_file() {
    let mut d = Diagram::default();
    let a = d.add_shape(Form::Rect, 0., 0., 120., 60.);
    let b = d.add_shape(Form::Ellipse, 300., 0., 100., 100.);
    d.shape_mut(a).unwrap().text = "Compte\n---\n+ solde: f32 <€>\n\\n & fin".into();
    d.shape_mut(b).unwrap().fill = true;
    let link = d.add_link(End::Shape(a), End::Shape(b), Head::Triangle, Route::Straight);
    d.link_mut(link).unwrap().text = "hérite".into();
    d.add_link(End::Point(5.5, -20.), End::Pin(a, 0.25, 0.), Head::Arrow, Route::Elbow);
    let svg = d.to_svg(COLORS[0]);
    assert!(svg.starts_with("<svg") && svg.contains("font-weight=\"bold\"") && svg.contains("&lt;€&gt;"));
    assert_eq!(Diagram::from_svg(&svg), Some(d.clone()));
    assert_eq!(Diagram::from_svg("<svg></svg>"), None);
    // Ids resume after the largest ones read back.
    let mut back = Diagram::from_svg(&svg).unwrap();
    assert_eq!(back.add_shape(Form::Note, 0., 0., 10., 10.), 5);

    // An attached stroke stops at the shapes' outline, facing each other.
    let (from, to) = d.ends(&d.links[0]).unwrap();
    assert!((119.9..=120.1).contains(&from.0) && (299.0..=301.).contains(&to.0));
    assert_eq!((d.shapes_under(10., 10., 6.).first(), d.shapes_under(200., 10., 6.).first()), (Some(&a), None));
    assert_eq!(d.links_at(200., 36., 6.), vec![link]);

    // Removing a shape takes its arrows along; copying an arrow follows its shapes.
    let copies = d.duplicate(&[a, b, link], 20.);
    assert_eq!((copies.len(), d.links.len()), (3, 3));
    d.remove(&[a]);
    assert_eq!((d.shapes.len(), d.links.len()), (3, 1));
}

#[test]
fn lays_out_text_and_borders() {
    let mut shape = Shape {
        id: 1,
        form: Form::Rect,
        x: 0.,
        y: 0.,
        w: 100.,
        h: 80.,
        text: "A\nB".into(),
        color: 0,
        fill: false,
        dashed: false,
        parent: None,
        operand: 0,
    };
    let (lines, rules) = shape.text_lines();
    assert!(rules.is_empty() && lines[0].centered && (lines[0].x, lines[0].y, lines[1].y) == (50., 22., 40.));
    shape.text = "Nom\n---\nchamp".into();
    let (lines, rules) = shape.text_lines();
    assert!(lines[0].bold && !lines[1].centered && lines[1].x == 8. && rules == [28.]);
    assert_eq!(shape.border((200., 40.)), (100., 40.));
    shape.form = Form::Diamond;
    assert_eq!(shape.border((50., -100.)), (50., 0.));
    assert_eq!(head(Head::Triangle, (10., 0.), (1., 0.)).0, [(10., 0.), (-2., 6.), (-2., -6.)]);
    assert_eq!(snap(14.), 10.);

    // Near an edge, an end sticks to the nearest quarter; in the middle, it stays free.
    shape.form = Form::Rect;
    assert_eq!(
        (shape.hook(50., 40.), shape.hook(97., 22.), shape.hook(30., 2.)),
        (End::Shape(1), End::Pin(1, 1., 0.25), End::Pin(1, 0.25, 0.))
    );
    // Elbow: facing each other, a jog halfway; otherwise a single corner.
    assert_eq!(
        route::elbow((0., 0.), (1., 0.), (100., 50.), (-1., 0.)),
        [(0., 0.), (50., 0.), (50., 50.), (100., 50.)]
    );
    assert_eq!(route::elbow((0., 0.), (1., 0.), (100., 0.), (-1., 0.)), [(0., 0.), (100., 0.)]);
    assert_eq!(route::elbow((0., 0.), (1., 0.), (100., 50.), (0., -1.)), [(0., 0.), (100., 0.), (100., 50.)]);
    let mut d = Diagram::default();
    let (a, b) = (d.add_shape(Form::Rect, 0., 0., 100., 60.), d.add_shape(Form::Rect, 300., 200., 100., 60.));
    let link = d.add_link(End::Pin(a, 0.5, 1.), End::Shape(b), Head::Triangle, Route::Elbow);
    let trace = d.trace(d.link(link).unwrap()).unwrap();
    // It leaves through the bottom of the first shape and arrives from the left of the second.
    assert_eq!(trace.points, [(50., 60.), (50., 230.), (300., 230.)]);
    assert_eq!((trace.heads.len(), trace.middle), (1, (90., 230.)));
    d.link_mut(link).unwrap().route = Route::Curve;
    assert_eq!(d.trace(d.link(link).unwrap()).unwrap().points.len(), 17);
}

#[test]
fn places_the_texts_at_the_ends_of_an_arrow() {
    let link = |from: (f32, f32), to: (f32, f32)| {
        let mut d = Diagram::default();
        let a = d.add_shape(Form::Rect, from.0, from.1, 100., 60.);
        let b = d.add_shape(Form::Rect, to.0, to.1, 100., 60.);
        let id = d.add_link(End::Shape(a), End::Shape(b), Head::Arrow, Route::Straight);
        let trace = d.trace(d.link(id).unwrap()).unwrap();
        (d, trace)
    };
    let at = |trace: &Trace, i: usize| Diagram::tip_label_at(&trace.tips[i], 0., 0, 1);
    // Leaving by the right, arriving by the left: beyond the head, above the stroke.
    let (_, t) = link((0., 0.), (300., 0.));
    assert_eq!((at(&t, 0), at(&t, 1)), ((108., 10., Anchor::Start), (282., 10., Anchor::End)));
    // The other way round.
    let (_, t) = link((300., 0.), (0., 0.));
    assert_eq!((at(&t, 0), at(&t, 1)), ((292., 10., Anchor::End), (118., 10., Anchor::Start)));
    // Leaving by the bottom, arriving by the top: right of the stroke, beyond the head.
    let (_, t) = link((0., 0.), (0., 200.));
    assert_eq!((at(&t, 0), at(&t, 1)), ((58., 68., Anchor::Start), (58., 164., Anchor::Start)));
    let (_, t) = link((0., 200.), (0., 0.));
    assert_eq!((at(&t, 0), at(&t, 1)), ((58., 174., Anchor::Start), (58., 78., Anchor::Start)));
    // Several lines stack away from the end; dragging moves the text along the stroke.
    let lines: Vec<f32> = (0..3).map(|i| Diagram::tip_label_at(&t.tips[1], 0., i, 3).1).collect();
    assert_eq!(lines, [78., 96., 114.]);
    assert_eq!(Diagram::tip_label_at(&t.tips[1], 40., 0, 1).1, 118.);
}

#[test]
fn end_texts_never_cover_the_shape_or_the_head() {
    // On the four sides, for every head and a text of one, three lines, and dragged away.
    for (from, to) in [
        ((0., 0.), (300., 0.)),
        ((300., 0.), (0., 0.)),
        ((0., 0.), (0., 200.)),
        ((0., 200.), (0., 0.)),
        ((0., 0.), (300., 200.)),
    ] {
        for head in [Head::None, Head::Arrow, Head::Triangle, Head::Diamond, Head::DiamondFull] {
            let mut d = Diagram::default();
            let a = d.add_shape(Form::Rect, from.0, from.1, 100., 60.);
            let b = d.add_shape(Form::Rect, to.0, to.1, 100., 60.);
            let id = d.add_link(End::Shape(a), End::Shape(b), head, Route::Straight);
            let link = d.link_mut(id).unwrap();
            link.start = head;
            (link.start_text, link.end_text) = ("0..*".into(), "role\nname\n+items".into());
            for along in [0., 25.] {
                d.link_mut(id).unwrap().start_along = along;
                d.link_mut(id).unwrap().end_along = along;
                let link = d.link(id).unwrap().clone();
                let trace = d.trace(&link).unwrap();
                for (slot, shape) in [(Slot::Start, a), (Slot::End, b)] {
                    let (x0, y0, x1, y1) = d.tip_label_box(&link, slot, &trace).unwrap();
                    let s = d.shape(shape).unwrap();
                    let apart = x1 <= s.x || x0 >= s.x + s.w || y1 <= s.y || y0 >= s.y + s.h;
                    assert!(
                        apart,
                        "{slot:?} text ({x0},{y0},{x1},{y1}) covers {:?} for {from:?} -> {to:?}, {head:?}",
                        (s.x, s.y)
                    );
                    // Nor the head: a head is within its reach of the end, along the stroke.
                    let tip = trace.tips[if slot == Slot::Start { 0 } else { 1 }];
                    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
                    let into = |c: (f32, f32)| (c.0 - tip.at.0) * tip.out.0 + (c.1 - tip.at.1) * tip.out.1;
                    let across = |c: (f32, f32)| ((c.0 - tip.at.0) * -tip.out.1 + (c.1 - tip.at.1) * tip.out.0).abs();
                    assert!(
                        corners.iter().all(|c| into(*c) >= tip.head - 0.01 || across(*c) > 8.),
                        "{slot:?} text touches its head"
                    );
                }
            }
        }
    }
    // The text is found under the pointer, and dragging it goes along the stroke, never past it.
    let mut d = Diagram::default();
    let a = d.add_shape(Form::Rect, 0., 0., 100., 60.);
    let b = d.add_shape(Form::Rect, 300., 0., 100., 60.);
    let id = d.add_link(End::Shape(a), End::Shape(b), Head::Arrow, Route::Straight);
    d.link_mut(id).unwrap().end_text = "0..*".into();
    let box_ = d.tip_label_box(d.link(id).unwrap(), Slot::End, &d.trace(d.link(id).unwrap()).unwrap()).unwrap();
    assert_eq!(d.tip_label_hit((box_.0 + box_.2) / 2., (box_.1 + box_.3) / 2.), Some((id, Slot::End)));
    assert_eq!((d.tip_label_hit(200., 100.), d.tip_label_hit(150., 30.)), (None, None));
    let link = d.link(id).unwrap();
    assert_eq!(
        (
            d.along_to(link, Slot::End, 290., 0.),
            d.along_to(link, Slot::End, 240., 0.),
            d.along_to(link, Slot::End, -500., 0.)
        ),
        (0., 42., 174.)
    );
}

#[test]
fn an_arrow_can_hold_on_to_the_middle_of_another() {
    let mut d = Diagram::default();
    let a = d.add_shape(Form::Rect, 0., 0., 100., 60.);
    let b = d.add_shape(Form::Rect, 300., 0., 100., 60.);
    let c = d.add_shape(Form::Rect, 150., 200., 100., 60.);
    let assoc = d.add_link(End::Shape(a), End::Shape(b), Head::None, Route::Straight);
    let class = d.add_link(End::Shape(c), End::Mid(assoc), Head::None, Route::Straight);
    // The dotted line ends in the middle of the association, and follows it.
    assert_eq!(d.mid(assoc), Some((200., 30.)));
    assert_eq!(d.ends(d.link(class).unwrap()).unwrap().1, (200., 30.));
    d.shape_mut(b).unwrap().x = 500.;
    assert_eq!(d.ends(d.link(class).unwrap()).unwrap().1, (300., 30.));
    // Found by the pointer near the middle, but not for the arrow itself.
    assert_eq!(
        (d.mid_at(305., 35., 16., None), d.mid_at(305., 35., 16., Some(assoc)), d.mid_at(200., 100., 16., None)),
        (Some(assoc), None, None)
    );
    // An arrow held by a middle has none to offer: no middle of a middle.
    let again = d.add_link(End::Shape(c), End::Mid(class), Head::None, Route::Straight);
    assert!(d.mid(class).is_none() && d.trace(d.link(again).unwrap()).is_none());
    d.remove(&[again]);
    // Copying the association with its class copies the hold; copying the class alone does not.
    let made = d.duplicate(&[a, b, c, assoc, class], 20.);
    assert_eq!(made.len(), 5);
    let copy = d.links.iter().find(|l| l.id == made[4]).unwrap();
    assert_eq!(copy.to, End::Mid(made[3]));
    let before = d.links.len();
    assert_eq!(d.duplicate(&[class], 20.).len(), 0);
    assert_eq!(d.links.len(), before);
    // Removing the association takes the class along; removing a shape takes the association, then the class.
    d.remove(&[a]);
    assert!(d.link(assoc).is_none() && d.link(class).is_none() && d.link(made[3]).is_some());
}

#[test]
fn the_new_heads_stop_the_stroke_where_they_begin() {
    let (u, tip) = ((1., 0.), (100., 0.));
    let ends = |head| {
        let (path, full, shorten) = head_path(head, tip, u);
        let xs: Vec<f32> = path
            .iter()
            .filter_map(|c| match c {
                Cmd::Move(x, _) | Cmd::Line(x, _) => Some(*x),
                _ => None,
            })
            .collect();
        (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max), full, shorten)
    };
    // A ball touches the tip with its edge; the stroke stops 12 before, where the ball's far edge is.
    assert_eq!(ends(Head::Ball), (88., 100., false, 12.));
    // A socket spans 8 on each side of the tip, apex back; the stroke stops at the apex.
    let (lo, hi, _, shorten) = ends(Head::Socket);
    assert_eq!((lo.round(), hi.round(), shorten), (92., 100., 8.));
    // A cross sits on the stroke, 8 before the tip, and does not shorten it.
    let (lo, hi, _, shorten) = ends(Head::Cross);
    assert_eq!((lo, hi, shorten), (87., 97., 0.));
    // Pointing any way, the head keeps its size.
    for u in [(0., 1.), (-1., 0.), (0., -1.)] {
        let (path, ..) = head_path(Head::Ball, (50., 50.), u);
        let (xs, ys): (Vec<f32>, Vec<f32>) = path
            .iter()
            .filter_map(|c| match c {
                Cmd::Move(x, y) | Cmd::Line(x, y) => Some((*x, *y)),
                _ => None,
            })
            .unzip();
        let (w, h) = (
            xs.iter().copied().fold(f32::MIN, f32::max) - xs.iter().copied().fold(f32::MAX, f32::min),
            ys.iter().copied().fold(f32::MIN, f32::max) - ys.iter().copied().fold(f32::MAX, f32::min),
        );
        assert!((w - 12.).abs() < 0.1 || (h - 12.).abs() < 0.1, "{u:?}: {w}x{h}");
    }
}

#[test]
fn containers_of_any_size_have_an_outline_and_a_title() {
    // From a point, while it is drawn, to a very large one; with no text, a one-letter name or a very long one.
    for (w, h) in [(0., 0.), (1., 1.), (10., 10.), (47., 17.), (48., 18.), (100., 100.), (10_000., 10_000.)] {
        for form in [Form::Package, Form::Frame, Form::Lane] {
            for text in ["", "a", "billing\npkg::billing\nthird", &"x".repeat(500), "日本語 😀"] {
                let shape = Shape {
                    id: 1,
                    form,
                    x: 5.,
                    y: 5.,
                    w,
                    h,
                    text: text.into(),
                    color: 0,
                    fill: false,
                    dashed: false,
                    parent: None,
                    operand: 0,
                };
                let (lines, rules) = shape.text_lines();
                assert!(
                    rules.is_empty() && lines.len() == text.split('\n').count() && !shape.outline().is_empty(),
                    "{form:?} {w}x{h} {text:?}"
                );
                assert!(
                    lines.iter().all(|l| l.x.is_finite() && l.y.is_finite())
                        && lines[0].bold
                        && lines.iter().skip(1).all(|l| !l.bold)
                );
                if form == Form::Package {
                    let Cmd::Line(tab, _) = shape.outline()[0][1] else { panic!() };
                    assert!(tab - 5. <= w.max(1.) + 0.01 && tab > 5., "tab {tab} of {w}");
                }
            }
        }
    }
}

#[test]
fn a_use_case_has_its_extension_points_under_its_name() {
    let shape = Shape {
        id: 1,
        form: Form::Ellipse,
        x: 0.,
        y: 0.,
        w: 200.,
        h: 100.,
        text: "Pay\n---\nextension points\nby card".into(),
        color: 0,
        fill: false,
        dashed: false,
        parent: None,
        operand: 0,
    };
    // In a diagram that reads styles: a block in the middle, all centered, a separator in the chord.
    let (lines, rules) = shape.text_lines_for(true);
    assert_eq!(
        lines.iter().map(|l| (l.text, l.y, l.centered, l.bold)).collect::<Vec<_>>(),
        [("Pay", 19., true, false), ("extension points", 45., true, false), ("by card", 63., true, false)]
    );
    assert_eq!(rules, [41.]);
    let (x0, x1) = shape.rule_span(41.);
    assert!((1.0..3.0).contains(&x0) && (197.0..199.0).contains(&x1), "{x0} {x1}");
    // Outside the ellipse the chord has no width; a rectangle has the whole width.
    assert_eq!(shape.rule_span(-500.), (100., 100.));
    assert_eq!(Shape { form: Form::Rect, ..shape.clone() }.rule_span(41.), (0., 200.));
    // In a diagram from before, the same text is as typed: a line of dashes among the others.
    let (lines, rules) = shape.text_lines_for(false);
    assert!(
        rules.is_empty()
            && lines.iter().map(|l| l.text).collect::<Vec<_>>() == ["Pay", "---", "extension points", "by card"]
    );
    // The rule of any chord of a flat or a tall ellipse stays inside it.
    for (w, h) in [(0., 0.), (10., 200.), (400., 20.), (1., 1.)] {
        let flat = Shape { w, h, ..shape.clone() };
        for y in [-10., 0., h / 2., h, h + 10.] {
            let (a, b) = flat.rule_span(y);
            assert!(a <= b && a >= flat.x - 0.01 && b <= flat.x + w.max(1.) + 0.01, "{w}x{h} at {y}: {a} {b}");
        }
    }
}

#[test]
fn the_shapes_of_state_machines_have_an_outline_of_any_size() {
    for (w, h) in [(0., 0.), (1., 1.), (8., 8.), (12., 12.), (26., 26.), (90., 8.), (300., 10.), (10_000., 3.)] {
        for form in [
            Form::Dot,
            Form::Final,
            Form::Terminate,
            Form::Bar,
            Form::Exit,
            Form::Composite,
            Form::Divider,
            Form::Behavior,
            Form::Pin,
            Form::Row,
            Form::Component,
            Form::Node,
        ] {
            for text in ["", "a", "a long name\nsecond line", "日本語 😀"] {
                let shape = Shape {
                    id: 1,
                    form,
                    x: 5.,
                    y: 5.,
                    w,
                    h,
                    text: text.into(),
                    color: 0,
                    fill: false,
                    dashed: false,
                    parent: None,
                    operand: 0,
                };
                let outline = shape.outline();
                assert!(!outline.is_empty() && shape.solid().iter().all(|i| *i < outline.len()), "{form:?} {w}x{h}");
                let finite = |p: &Vec<Cmd>| {
                    p.iter().all(|c| match *c {
                        Cmd::Move(x, y) | Cmd::Line(x, y) => x.is_finite() && y.is_finite(),
                        _ => true,
                    })
                };
                assert!(outline.iter().all(finite), "{form:?} {w}x{h}");
                let (lines, _) = shape.text_lines();
                assert_eq!(lines.len(), text.split('\n').count());
                // Where a link meets it is on its outline's box, never at the center of a point.
                let border = shape.border((1e4, 5. + h / 2.));
                assert!(
                    border.0.is_finite() && border.0 >= 4. && border.0 <= 5. + w.max(2.) + 0.01,
                    "{form:?} {w}x{h}: {border:?}"
                );
            }
        }
    }
    // Filled solid: a dot, a bar, the dot of a final state; nothing else.
    let solid = |form| {
        Shape {
            id: 1,
            form,
            x: 0.,
            y: 0.,
            w: 20.,
            h: 20.,
            text: String::new(),
            color: 0,
            fill: false,
            dashed: false,
            parent: None,
            operand: 0,
        }
        .solid()
        .to_vec()
    };
    assert_eq!(
        (solid(Form::Dot), solid(Form::Bar), solid(Form::Final), solid(Form::Rect), solid(Form::Exit)),
        (vec![0], vec![0], vec![1], vec![], vec![])
    );
    // A composite state holds shapes and has its name in a header, like a lane.
    assert!(Form::Composite.holds() && !Form::Dot.holds());
    let composite = Shape {
        id: 1,
        form: Form::Composite,
        x: 0.,
        y: 0.,
        w: 200.,
        h: 100.,
        text: "Active".into(),
        color: 0,
        fill: false,
        dashed: false,
        parent: None,
        operand: 0,
    };
    let (lines, _) = composite.text_lines();
    assert_eq!((lines[0].centered, lines[0].bold, lines[0].y), (true, true, 4.));
}

#[test]
fn a_transition_from_a_state_to_itself_is_a_loop() {
    for form in [Form::Rect, Form::Round, Form::Ellipse, Form::Diamond, Form::Dot] {
        let mut d = Diagram::default();
        let s = d.add_shape(form, 100., 100., 120., 60.);
        let ids: Vec<u32> =
            (0..4).map(|_| d.add_link(End::Shape(s), End::Shape(s), Head::Arrow, Route::Elbow)).collect();
        let mut reached: Vec<f32> = Vec::new();
        for id in &ids {
            let trace = d.trace(d.link(*id).unwrap()).unwrap();
            let (first, last) = (trace.points[0], *trace.points.last().unwrap());
            // It leaves by the right side and comes back into the top, outside the shape in between.
            assert!(first.0 >= 100. + 120. / 2. && last.1 <= 100. + 60. / 2., "{form:?}: {:?}", trace.points);
            assert!(
                trace.points.len() >= 4 && trace.points.windows(2).all(|w| w[0].0 == w[1].0 || w[0].1 == w[1].1),
                "{form:?}: {:?}",
                trace.points
            );
            let top = trace.points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            assert!(top < 100., "{form:?}: the loop rises above the shape");
            assert_eq!(trace.heads.len(), 1);
            reached.push(top);
        }
        // Each further loop is wider: none on top of another.
        assert!(reached.windows(2).all(|w| w[1] < w[0]), "{form:?}: {reached:?}");
    }
    // A loop on a shape inside a frame, and a plain arrow to another shape, are not confused with it.
    let mut d = Diagram::default();
    let (a, b) = (d.add_shape(Form::Rect, 0., 0., 100., 60.), d.add_shape(Form::Rect, 300., 0., 100., 60.));
    let own = d.add_link(End::Shape(a), End::Shape(a), Head::Arrow, Route::Straight);
    let other = d.add_link(End::Shape(a), End::Shape(b), Head::Arrow, Route::Straight);
    assert!(d.trace(d.link(own).unwrap()).unwrap().points.len() > 2);
    assert_eq!(d.trace(d.link(other).unwrap()).unwrap().points.len(), 2);
}

#[test]
fn an_arrow_turned_around_has_its_ends_heads_and_texts_changed_and_still_reads_back() {
    let mut d = Diagram::blank();
    let (a, b) = (d.add_shape(Form::Rect, 0., 0., 100., 60.), d.add_shape(Form::Rect, 300., 0., 100., 60.));
    let id = d.add_link(End::Shape(a), End::Pin(b, 0., 0.5), Head::None, Route::Straight);
    let link = d.link_mut(id).unwrap();
    (link.end, link.start_text, link.end_text, link.end_along) = (Head::Triangle, "1".into(), "0..*".into(), 12.);
    assert!(d.reverse(id));
    let link = d.link(id).unwrap();
    assert_eq!(
        (link.from, link.to, link.start, link.end),
        (End::Pin(b, 0., 0.5), End::Shape(a), Head::Triangle, Head::None)
    );
    assert_eq!(
        (link.start_text.as_str(), link.end_text.as_str(), link.start_along, link.end_along),
        ("0..*", "1", 12., 0.)
    );
    assert!(d.reverse(id) && d.link(id).unwrap().from == End::Shape(a));
    // Twice is no change; the file reads back the same; what is not an arrow, or holds on to a middle, is not turned.
    assert_eq!(Diagram::from_svg(&d.to_svg(COLORS[0])).as_ref(), Some(&d));
    assert!(!d.reverse(999) && !d.reverse(a));
    let held = d.add_link(End::Shape(a), End::Mid(id), Head::None, Route::Straight);
    assert!(!d.reverse(held));
}

#[test]
fn one_default_size_for_every_source() {
    assert_eq!(Form::Lifeline.default_size(), (110., 276.));
    assert_eq!(Form::Package.default_size(), (220., 150.));
    let p = |form| crate::library::presets().into_iter().find(|p| p.form == form).map(|p| (p.w, p.h));
    assert_eq!(p(Form::Lifeline), Some(Form::Lifeline.default_size()));
    assert_eq!(p(Form::Package), Some(Form::Package.default_size()));
}
