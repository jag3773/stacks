use super::*;
use crate::xml;

const MARK: &str = "<metadata id=\"stacks-diagram\">";
const EARLIER_MARK: &str = "<metadata id=\"bref-diagram\">";

impl Diagram {
    pub fn to_svg(&self, neutral: u32) -> String {
        let color = |i: u8| format!("#{:06x}", if i == 0 { neutral } else { COLORS[i as usize % COLORS.len()] });
        let scene = self.scene(None);
        let (x0, y0, x1, y1) = self.bounds_of(&scene.traces).unwrap_or((0., 0., 100., 60.));
        let (x0, y0, w, h) = (x0 - 16., y0 - 16., x1 - x0 + 32., y1 - y0 + 32.);
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\" fill=\"none\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" font-family=\"sans-serif\" font-size=\"{FONT}\">\n",
            num(w),
            num(h),
            num(x0),
            num(y0),
            num(w),
            num(h),
        );
        for item in &scene.items {
            match item {
                Item::Path(stroke) => {
                    let ink = color(stroke.ink);
                    let fill = match stroke.fill {
                        Fill::None => String::new(),
                        Fill::Tint => format!(" fill=\"{ink}\" fill-opacity=\"0.15\""),
                        Fill::Solid => format!(" fill=\"{ink}\""),
                    };
                    let dash = if stroke.dashed { " stroke-dasharray=\"6 4\"" } else { "" };
                    let _ = writeln!(out, "<path d=\"{}\" stroke=\"{ink}\"{fill}{dash}/>", path_d(&stroke.path));
                }
                Item::Text(label) => text(&mut out, label, &color(label.ink)),
            }
        }
        let _ = write!(out, "{MARK}\n{}</metadata>\n</svg>\n", xml::escape(&self.source()));
        out
    }

    fn source(&self) -> String {
        let tip = |head: Head| Head::ALL.iter().find(|(h, _)| *h == head).map_or("none", |(_, n)| n);
        let end = |end: End| match end {
            End::Shape(id) => format!("s{id}"),
            End::Pin(id, fx, fy) => format!("s{id}@{fx},{fy}"),
            End::Point(x, y) => format!("p{},{}", num(x), num(y)),
            End::Mid(id) => format!("m{id}"),
            End::Life(id) => format!("l{id}"),
        };
        let text = |text: &str| text.replace('\\', "\\\\").replace('\n', "\\n");
        let mut out = format!(
            "version {}\n{}{}",
            self.needed(),
            if self.rich { "rich 1\n" } else { "" },
            if self.numbered { "numbered 1\n" } else { "" }
        );
        for s in &self.shapes {
            let _ = writeln!(
                out,
                "shape {} {} {} {} {} {} {} {} {} {}",
                s.id,
                s.form.name(),
                num(s.x),
                num(s.y),
                num(s.w),
                num(s.h),
                s.color,
                s.fill as u8,
                s.dashed as u8,
                text(&s.text)
            );
        }
        for l in &self.links {
            let route = Route::ALL.iter().find(|(r, _)| *r == l.route).map_or("straight", |(_, n)| n);
            let _ = writeln!(
                out,
                "link {} {} {} {} {} {route} {} {} {}",
                l.id,
                end(l.from),
                end(l.to),
                tip(l.start),
                tip(l.end),
                l.color,
                l.dashed as u8,
                text(&l.text)
            );
        }
        for s in self.shapes.iter().filter(|s| s.parent.is_some()) {
            let _ = writeln!(
                out,
                "in {} {}{}",
                s.id,
                s.parent.unwrap_or(0),
                if s.operand != 0 { format!(" {}", s.operand) } else { String::new() }
            );
        }
        for l in self.links.iter().filter(|l| l.holder.is_some()) {
            let _ = writeln!(out, "held {} {} {}", l.id, l.holder.unwrap_or(0), l.operand);
        }
        let field = |t: &str| t.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
        for l in self.links.iter().filter(|l| l.has_end_texts()) {
            let _ = writeln!(
                out,
                "ends {} {}\t{}\t{}\t{}",
                l.id,
                field(&l.start_text),
                field(&l.end_text),
                num(l.start_along),
                num(l.end_along)
            );
        }
        for line in &self.kept {
            let _ = writeln!(out, "{line}");
        }
        out
    }

    fn source_of(svg: &str) -> Option<String> {
        let body = svg.split_once(MARK).or_else(|| svg.split_once(EARLIER_MARK))?.1.split_once("</metadata>")?.0;
        Some(body.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
    }

    fn version_of(source: &str) -> u32 {
        match source.lines().find(|l| is_version(l)) {
            Some(line) => line.strip_prefix("version ").and_then(|v| v.parse().ok()).unwrap_or(u32::MAX),
            None => 0,
        }
    }

    pub fn newer(svg: &str) -> bool {
        Diagram::source_of(svg).is_some_and(|source| Diagram::version_of(&source) > VERSION)
    }

    pub fn from_svg(svg: &str) -> Option<Diagram> {
        let body = Diagram::source_of(svg)?;
        if Diagram::version_of(&body) > VERSION {
            return None;
        }
        let text = |raw: &str| {
            let (mut out, mut chars) = (String::new(), raw.chars());
            while let Some(c) = chars.next() {
                match (c == '\\').then(|| chars.next()).flatten() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => out.push(c),
                }
            }
            out
        };
        let end = |raw: &str| match raw.split_at_checked(1)? {
            ("s", id) => match id.split_once('@') {
                Some((id, at)) => at
                    .split_once(',')
                    .and_then(|(fx, fy)| Some(End::Pin(id.parse().ok()?, fx.parse().ok()?, fy.parse().ok()?))),
                None => Some(End::Shape(id.parse().ok()?)),
            },
            ("p", at) => at.split_once(',').and_then(|(x, y)| Some(End::Point(x.parse().ok()?, y.parse().ok()?))),
            ("m", id) => Some(End::Mid(id.parse().ok()?)),
            ("l", id) => Some(End::Life(id.parse().ok()?)),
            _ => None,
        };
        let mut diagram = Diagram::default();
        let mut declared = false;
        let mut ends: Vec<(&str, &str)> = Vec::new();
        let mut held: Vec<(&str, &str)> = Vec::new();
        let mut in_fragments: Vec<(&str, &str)> = Vec::new();
        for line in body.lines() {
            let version = !declared && is_version(line);
            declared |= version;
            if version || line.trim().is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("ends ") {
                ends.push((line, rest));
                continue;
            }
            if let Some(rest) = line.strip_prefix("in ") {
                held.push((line, rest));
                continue;
            }
            if let Some(rest) = line.strip_prefix("held ") {
                in_fragments.push((line, rest));
                continue;
            }
            let mut read = || -> Option<()> {
                if let Some(rest) = line.strip_prefix("shape ") {
                    let f: Vec<&str> = rest.splitn(10, ' ').collect();
                    let n = |i: usize| f.get(i)?.parse::<f32>().ok();
                    diagram.shapes.push(Shape {
                        id: f.first()?.parse().ok()?,
                        form: Form::named(f.get(1)?)?,
                        x: n(2)?,
                        y: n(3)?,
                        w: n(4)?,
                        h: n(5)?,
                        color: f.get(6)?.parse().ok()?,
                        fill: *f.get(7)? == "1",
                        dashed: *f.get(8)? == "1",
                        text: text(f.get(9).unwrap_or(&"")),
                        parent: None,
                        operand: 0,
                    });
                    Some(())
                } else if line == "rich 1" {
                    diagram.rich = true;
                    Some(())
                } else if line == "numbered 1" {
                    diagram.numbered = true;
                    Some(())
                } else if let Some(rest) = line.strip_prefix("link ") {
                    let f: Vec<&str> = rest.splitn(9, ' ').collect();
                    let tip =
                        |i: usize| Head::ALL.iter().find(|(_, name)| Some(name) == f.get(i)).map(|(head, _)| *head);
                    diagram.links.push(Link {
                        id: f.first()?.parse().ok()?,
                        from: end(f.get(1)?)?,
                        to: end(f.get(2)?)?,
                        start: tip(3)?,
                        end: tip(4)?,
                        route: Route::ALL.iter().find(|(_, name)| Some(name) == f.get(5)).map(|(route, _)| *route)?,
                        color: f.get(6)?.parse().ok()?,
                        dashed: *f.get(7)? == "1",
                        text: text(f.get(8).unwrap_or(&"")),
                        ..Link::blank()
                    });
                    Some(())
                } else {
                    None
                }
            };
            if read().is_none() {
                diagram.kept.push(line.to_string());
            }
        }
        for (line, rest) in held {
            let read = || -> Option<(u32, u32, u32)> {
                let mut f = rest.split(' ');
                let (id, parent): (u32, u32) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
                let operand = f.next().map_or(Some(0), |o| o.parse().ok())?;
                (id != parent && f.next().is_none()).then_some((id, parent, operand))
            };
            match read().filter(|(id, parent, _)| diagram.shape(*id).is_some() && diagram.shape(*parent).is_some()) {
                Some((id, parent, operand)) => {
                    if let Some(shape) = diagram.shape_mut(id) {
                        (shape.parent, shape.operand) = (Some(parent), operand);
                    }
                }
                None => diagram.kept.push(line.to_string()),
            }
        }
        diagram.arrange();
        for (line, rest) in in_fragments {
            let mut read = || -> Option<()> {
                let f: Vec<&str> = rest.split(' ').collect();
                let (id, fragment, operand): (u32, u32, u32) =
                    (f.first()?.parse().ok()?, f.get(1)?.parse().ok()?, f.get(2)?.parse().ok()?);
                (f.len() == 3).then_some(())?;
                diagram.shape(fragment).filter(|s| s.form == Form::Fragment)?;
                let link = diagram.links.iter_mut().find(|l| l.id == id)?;
                (link.holder, link.operand) = (Some(fragment), operand);
                Some(())
            };
            if read().is_none() {
                diagram.kept.push(line.to_string());
            }
        }
        for (line, rest) in ends {
            let mut read = || -> Option<()> {
                let (id, fields) = rest.split_once(' ')?;
                let f: Vec<&str> = fields.split('\t').collect();
                let id: u32 = id.parse().ok()?;
                let link = diagram.links.iter_mut().find(|l| l.id == id)?;
                (link.start_text, link.end_text) = (text(f.first()?), text(f.get(1)?));
                (link.start_along, link.end_along) = (f.get(2)?.parse().ok()?, f.get(3)?.parse().ok()?);
                Some(())
            };
            if read().is_none() {
                diagram.kept.push(line.to_string());
            }
        }
        let owned = diagram.kept.iter().filter_map(|l| l.split(' ').nth(1)?.parse().ok());
        let ids = diagram.shapes.iter().map(|s| s.id).chain(diagram.links.iter().map(|l| l.id)).chain(owned);
        diagram.next = ids.max().unwrap_or(0);
        Some(diagram)
    }
}

fn text(out: &mut String, label: &Label, ink: &str) {
    let spans = &label.spans;
    if spans.is_empty() {
        return;
    }
    let anchor = match label.anchor {
        Anchor::Start => "",
        Anchor::Middle => " text-anchor=\"middle\"",
        Anchor::End => " text-anchor=\"end\"",
    };
    let uniform = spans.windows(2).all(|w| w[0].style == w[1].style);
    let (attrs, body) = match uniform {
        true => (style_attrs(spans[0].style), xml::escape(&spans.iter().map(|s| s.text.as_str()).collect::<String>())),
        false => (
            String::new(),
            spans.iter().map(|s| format!("<tspan{}>{}</tspan>", style_attrs(s.style), xml::escape(&s.text))).collect(),
        ),
    };
    let _ = writeln!(
        out,
        "<text x=\"{}\" y=\"{}\"{anchor}{attrs} fill=\"{ink}\" stroke=\"none\">{body}</text>",
        num(label.x),
        num(label.y + FONT)
    );
}

fn style_attrs(style: Style) -> String {
    let mut out = String::new();
    if style.bold {
        out += " font-weight=\"bold\"";
    }
    if style.italic {
        out += " font-style=\"italic\"";
    }
    match (style.under, style.strike) {
        (true, true) => out += " text-decoration=\"underline line-through\"",
        (true, false) => out += " text-decoration=\"underline\"",
        (false, true) => out += " text-decoration=\"line-through\"",
        _ => {}
    }
    if style.code {
        out += " font-family=\"monospace\"";
    }
    out
}

fn is_version(line: &str) -> bool {
    line == "version" || line.starts_with("version ")
}

fn num(v: f32) -> String {
    let v = (v * 10.).round() / 10.;
    if v.fract() == 0. { format!("{v:.0}") } else { format!("{v:.1}") }
}

fn path_d(path: &[Cmd]) -> String {
    let mut d = String::new();
    for cmd in path {
        let _ = match *cmd {
            Cmd::Move(x, y) => write!(d, "M{} {}", num(x), num(y)),
            Cmd::Line(x, y) => write!(d, "L{} {}", num(x), num(y)),
            Cmd::Curve(a, b, c, e, x, y) => {
                write!(d, "C{} {} {} {} {} {}", num(a), num(b), num(c), num(e), num(x), num(y))
            }
            Cmd::Close => write!(d, "Z"),
        };
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(source: &str) -> String {
        format!("<svg>\n{MARK}\n{}</metadata>\n</svg>\n", xml::escape(source))
    }

    #[test]
    fn a_file_with_the_earlier_mark_opens_and_is_saved_with_the_new_one() {
        let current = file("version 1\nshape 1 rect 0 0 100 60 0 0 0 A\n");
        let earlier = current.replace(MARK, EARLIER_MARK);
        assert_ne!(earlier, current);
        let opened = Diagram::from_svg(&earlier).unwrap();
        assert_eq!(opened.shapes[0].text, "A");
        let saved = opened.to_svg(0);
        assert!(saved.contains(MARK) && !saved.contains(EARLIER_MARK));
        assert!(Diagram::newer(&file("version 99\n").replace(MARK, EARLIER_MARK)));
    }

    fn rich_sample() -> Diagram {
        let mut d = Diagram::blank();
        for (i, (form, _)) in Form::ALL.iter().enumerate() {
            let (w, h) = form.default_size();
            let s = d.add_shape_mut(*form, (i % 8) as f32 * 300., (i / 8) as f32 * 260. - 600., w, h);
            s.text = format!("{form:?} *it* **b**\n---\n+ x: int");
            (s.color, s.fill, s.dashed) = ((i % 4) as u8, i % 3 == 0, i % 5 == 0);
        }
        let a = d.add_shape(Form::Rect, 0., 800., 200., 80.);
        d.shape_mut(a).unwrap().text = "Shape\n---\n+ area(): f32\n---\n~~old~~ `List<T>` <&>".into();
        let b = d.add_shape(Form::Ellipse, 400., 800., 120., 80.);
        let l = d.add_link(End::Shape(a), End::Shape(b), Head::Triangle, Route::Elbow);
        let link = d.link_mut(l).unwrap();
        (link.text, link.start_text, link.end_text, link.color, link.dashed) =
            ("*calls*\nsecond".into(), "1..*".into(), "role\n+x".into(), 2, true);
        link.start = Head::Diamond;
        let lives: Vec<u32> =
            (0..3).map(|i| d.add_shape(Form::Lifeline, 100. + 180. * i as f32, 1000., 100., 200.)).collect();
        let frag = d.add_shape(Form::Fragment, 60., 1060., 500., 100.);
        d.shape_mut(frag).unwrap().text = "alt\n[ok]\n[else]".into();
        let mut say = Vec::new();
        for (from, to, end, dashed, text) in [
            (0, 1, Head::TriangleFull, false, "call"),
            (1, 2, Head::Arrow, true, "«create»"),
            (2, 1, Head::Arrow, true, "back"),
            (1, 2, Head::TriangleFull, false, "«destroy»"),
        ] {
            let id = d.add_link(End::Life(lives[from]), End::Life(lives[to]), Head::None, Route::Straight);
            let link = d.link_mut(id).unwrap();
            (link.end, link.dashed, link.text) = (end, dashed, text.into());
            say.push(id);
        }
        d.numbered = true;
        d.set_parent(say[0], Some(frag));
        d.normalise();
        d
    }

    #[test]
    fn svg_of_a_rich_sample_is_unchanged() {
        let svg = rich_sample().to_svg(COLORS[0]);
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/src/diagram/fixtures/rich.svg");
        if std::env::var_os("BLESS").is_some() {
            std::fs::write(fixture, &svg).unwrap();
        }
        assert!(svg == std::fs::read_to_string(fixture).unwrap(), "to_svg changed: compare with {fixture}");
    }

    #[test]
    fn keeps_the_lines_it_cannot_read() {
        let shape = "shape 1 rect 0 0 100 60 0 0 0 A";
        let kept = [
            "shape 9 hexagon 5 5 10 10 0 0 0 <&> é 日本 😀",
            "note 4 &lt; &amp; ]]> \\\\ \u{3000}",
            "link 3 s1",
            "version 1",
            &format!("shape 7 oval {}", "x".repeat(10_000)),
        ];
        let source = format!(
            "version 1\n{shape}\n{}\nlink 2 s1 s9 none arrow straight 0 0 x\n\n   \n{}\n",
            kept[0],
            kept[1..].join("\n")
        );
        let mut d = Diagram::from_svg(&file(&source)).unwrap();
        assert_eq!((d.shapes.len(), d.links.len()), (1, 1));
        assert_eq!(d.kept, kept);
        assert!(d.trace(&d.links[0]).is_none());
        let svg = d.to_svg(COLORS[0]);
        let source = Diagram::source_of(&svg).unwrap();
        assert!(kept.iter().all(|line| source.lines().any(|l| l == *line)));
        let back = Diagram::from_svg(&svg).unwrap();
        assert_eq!((back.to_svg(COLORS[0]), &back), (svg, &d));
        assert_eq!(d.add_shape(Form::Rect, 0., 0., 10., 10.), 10);
    }

    #[test]
    fn refuses_what_a_newer_version_wrote() {
        let shape = "shape 1 rect 0 0 100 60 0 0 0 A\n";
        for version in [&(VERSION + 1).to_string(), "99999999999", "-1", "1.5", "x", " 1", "", "1 "] {
            let svg = file(&format!("version {version}\n{shape}"));
            assert!((Diagram::from_svg(&svg), Diagram::newer(&svg)) == (None, true), "version {version:?}");
        }
        let svg = file(&format!("{shape}version\n"));
        assert!((Diagram::from_svg(&svg), Diagram::newer(&svg)) == (None, true));
        assert!(Diagram::newer(&file(&format!("{shape}version {}\n", VERSION + 1))));
        for source in ["version 0\n", "version 1\n", "", "\n"] {
            let svg = file(&format!("{source}{shape}"));
            assert!(
                Diagram::from_svg(&svg).is_some_and(|d| d.shapes.len() == 1) && !Diagram::newer(&svg),
                "{source:?}"
            );
        }
        assert_eq!(Diagram::from_svg(&file("")), Some(Diagram::default()));
        assert!(!Diagram::newer("<svg></svg>") && !Diagram::newer(""));
    }

    #[test]
    fn an_old_file_opens_as_it_was() {
        let old = "shape 1 rect 0 0 120 60 0 0 0 Ledger\\n---\\n+ funds\nshape 2 ellipse 300 0 100 100 1 1 0 \nlink 3 s1 s2@0.5,1 none triangle elbow 0 1 naïve\n";
        let d = Diagram::from_svg(&file(old)).unwrap();
        assert!(d.kept.is_empty() && (d.shapes.len(), d.links.len()) == (2, 1));
        let svg = d.to_svg(COLORS[0]);
        assert_eq!(Diagram::source_of(&svg).unwrap().trim_start(), format!("version 1\n{old}"));
        assert_eq!(Diagram::from_svg(&svg).unwrap().to_svg(COLORS[0]), svg);
    }

    #[test]
    fn styled_text_is_written_and_read_back() {
        let mut d = Diagram::blank();
        let a = d.add_shape(Form::Rect, 0., 0., 200., 80.);
        d.shape_mut(a).unwrap().text = "*Shape*\n---\n+ <u>count</u>: int\n+ **area**(): f32\n~~old~~ `List<T>`".into();
        let b = d.add_shape(Form::Rect, 300., 0., 100., 40.);
        d.shape_mut(b).unwrap().text = "*whole line*".into();
        let link = d.add_link(End::Shape(a), End::Shape(b), Head::Arrow, Route::Straight);
        d.link_mut(link).unwrap().text = "*calls*".into();
        let svg = d.to_svg(COLORS[0]);
        assert!(
            svg.contains("<tspan font-style=\"italic\">Shape</tspan>") || svg.contains("font-style=\"italic\" fill"),
            "{svg}"
        );
        assert!(
            svg.contains("<tspan text-decoration=\"underline\">count</tspan>")
                && svg.contains("<tspan font-weight=\"bold\">area</tspan>")
        );
        assert!(
            svg.contains("text-decoration=\"line-through\"") && svg.contains("font-family=\"monospace\">List&lt;T&gt;")
        );
        assert!(svg.contains("font-style=\"italic\" fill=\"#7d8590\" stroke=\"none\">whole line</text>"));
        assert!(!svg.contains(">*Shape*<") && Diagram::source_of(&svg).unwrap().contains("*Shape*"));
        assert_eq!(
            Diagram::source_of(&svg).unwrap().trim_start().lines().take(2).collect::<Vec<_>>(),
            ["version 2", "rich 1"]
        );
        let back = Diagram::from_svg(&svg).unwrap();
        assert!(back.rich && back == d && back.to_svg(COLORS[0]) == svg);
    }

    #[test]
    fn a_diagram_from_before_styles_keeps_its_stars() {
        let mut d = Diagram::default();
        let a = d.add_shape(Form::Rect, 0., 0., 100., 40.);
        d.shape_mut(a).unwrap().text = "a * b * c *d* <u>e</u>".into();
        let svg = d.to_svg(COLORS[0]);
        assert!(
            svg.contains(">a * b * c *d* &lt;u&gt;e&lt;/u&gt;</text>")
                && !svg.contains("italic")
                && !svg.contains("tspan")
        );
        assert_eq!(Diagram::source_of(&svg).unwrap().trim_start().lines().next(), Some("version 1"));
        assert!(!Diagram::from_svg(&svg).unwrap().rich);
    }

    #[test]
    fn the_texts_at_the_ends_of_an_arrow_have_a_line_of_their_own() {
        let mut d = Diagram::blank();
        let a = d.add_shape(Form::Rect, 0., 0., 100., 60.);
        let b = d.add_shape(Form::Rect, 300., 0., 100., 60.);
        let link = d.add_link(End::Shape(a), End::Shape(b), Head::DiamondFull, Route::Straight);
        let l = d.link_mut(link).unwrap();
        (l.text, l.start_text, l.end_text, l.start_along, l.end_along) =
            ("owns".into(), "1".into(), "0..*\n+items\t| \\ é 日本 😀 <&>".into(), 12.5, 0.);
        let svg = d.to_svg(COLORS[0]);
        let source = Diagram::source_of(&svg).unwrap();
        assert_eq!(source.trim_start().lines().take(2).collect::<Vec<_>>(), ["version 3", "rich 1"]);
        assert!(
            source.contains("\nlink 3 s1 s2 none fulldiamond straight 0 0 owns\n")
                && source.contains("\nends 3 1\t0..*\\n+items\\t| \\\\ é 日本 😀 <&>\t12.5\t0\n")
        );
        assert!(
            svg.contains(">1</text>")
                && svg.contains("text-anchor=\"end\" fill=\"#7d8590\" stroke=\"none\">0..*</text>"),
            "{svg}"
        );
        let back = Diagram::from_svg(&svg).unwrap();
        assert!(back == d && back.to_svg(COLORS[0]) == svg);
        let mut plain = d.clone();
        let l = plain.link_mut(link).unwrap();
        (l.start_text, l.end_text) = (String::new(), String::new());
        l.start_along = 0.;
        let source = Diagram::source_of(&plain.to_svg(COLORS[0])).unwrap();
        assert!(!source.contains("ends ") && source.contains("version 2\n"));
        let svg = file(
            "version 3\nshape 1 rect 0 0 10 10 0 0 0 \nshape 2 rect 50 0 10 10 0 0 0 \nlink 3 s1 s2 none arrow straight 0 0 \nends 9 a\tb\t0\t0\nends 3 only\nends x\n",
        );
        let d = Diagram::from_svg(&svg).unwrap();
        assert_eq!(d.kept, ["ends 9 a\tb\t0\t0", "ends 3 only", "ends x"]);
        assert!(!d.links[0].has_end_texts());
    }

    #[test]
    fn draws_a_class_with_its_notation() {
        let mut d = Diagram::blank();
        let a = d.add_shape(Form::Rect, 0., 0., 240., 160.);
        d.shape_mut(a).unwrap().text = "«abstract»\nShape\n---\n+ static count: int\n- /area: f32 {readOnly}\n---\n+ abstract draw()\n+ see | the \\ note".into();
        let svg = d.to_svg(COLORS[0]);
        assert!(svg.contains("text-anchor=\"middle\" fill=\"#7d8590\" stroke=\"none\">«abstract»</text>"), "{svg}");
        assert!(
            svg.contains("font-weight=\"bold\" font-style=\"italic\" fill=\"#7d8590\" stroke=\"none\">Shape</text>"),
            "{svg}"
        );
        assert!(
            svg.contains("font-style=\"italic\"")
                && svg.contains("text-decoration=\"underline\" fill=\"#7d8590\" stroke=\"none\">+ count: int</text>"),
            "{svg}"
        );
        let drawing = svg.split("<metadata").next().unwrap();
        assert!(
            drawing.contains(">+ draw()</text>") && !drawing.contains("static ") && !drawing.contains("abstract draw")
        );
        assert!(svg.contains(">+ see | the \\ note</text>") && svg.contains(">- /area: f32 {readOnly}</text>"));
        assert!(Diagram::source_of(&svg).unwrap().contains("+ static count: int"));
        d.rich = false;
        let old = d.to_svg(COLORS[0]);
        assert!(
            old.contains(">+ static count: int</text>")
                && old.contains(">«abstract»</text>")
                && !old.contains("italic"),
            "{old}"
        );
    }

    #[test]
    fn what_a_build_before_cannot_draw_asks_for_version_4() {
        let mut d = Diagram::default();
        let a = d.add_shape(Form::Rect, 0., 0., 100., 60.);
        let b = d.add_shape(Form::Rect, 300., 0., 100., 60.);
        let link = d.add_link(End::Shape(a), End::Shape(b), Head::Arrow, Route::Straight);
        let version = |d: &Diagram| {
            Diagram::source_of(&d.to_svg(COLORS[0])).unwrap().trim_start().lines().next().unwrap().to_string()
        };
        assert_eq!(version(&d), "version 1");
        for change in ["cross", "ball", "socket", "mid", "branch"] {
            let mut d = d.clone();
            match change {
                "cross" => d.link_mut(link).unwrap().end = Head::Cross,
                "ball" => d.link_mut(link).unwrap().start = Head::Ball,
                "socket" => d.link_mut(link).unwrap().end = Head::Socket,
                "mid" => drop(d.add_link(End::Shape(a), End::Mid(link), Head::None, Route::Straight)),
                _ => drop(d.add_shape(Form::Branch, 150., 150., 40., 40.)),
            }
            let svg = d.to_svg(COLORS[0]);
            assert_eq!(version(&d), "version 4", "{change}");
            assert_eq!(Diagram::from_svg(&svg).as_ref(), Some(&d), "{change}");
            assert_eq!(Diagram::from_svg(&svg).unwrap().to_svg(COLORS[0]), svg, "{change}");
        }
        d.add_link(End::Shape(a), End::Mid(link), Head::None, Route::Straight);
        assert!(Diagram::source_of(&d.to_svg(COLORS[0])).unwrap().contains("\nlink 4 s1 m3 none none straight 0 0 \n"));
    }

    #[test]
    fn what_a_shape_holds_has_a_line_of_its_own() {
        let mut d = Diagram::blank();
        let pack = d.add_shape(Form::Package, 0., 0., 300., 200.);
        d.shape_mut(pack).unwrap().text = "billing\npkg::billing".into();
        let frame = d.add_shape(Form::Frame, 20., 40., 200., 140.);
        d.shape_mut(frame).unwrap().text = "System".into();
        let a = d.add_shape(Form::Rect, 40., 90., 80., 40.);
        let lane = d.add_shape(Form::Lane, 400., 0., 160., 300.);
        d.shape_mut(lane).unwrap().text = "Customer".into();
        assert!(d.set_parent(frame, Some(pack)) && d.set_parent(a, Some(frame)));
        let svg = d.to_svg(COLORS[0]);
        let source = Diagram::source_of(&svg).unwrap();
        assert_eq!(source.trim_start().lines().take(2).collect::<Vec<_>>(), ["version 5", "rich 1"]);
        assert!(
            source.contains(&format!("\nin {frame} {pack}\n"))
                && source.contains(&format!("\nin {a} {frame}\n"))
                && !source.contains(&format!("in {pack} "))
        );
        assert!(
            svg.contains(">billing</text>")
                && svg.contains(">pkg::billing</text>")
                && svg.contains("text-anchor=\"middle\"")
                && svg.contains(">Customer</text>"),
            "{svg}"
        );
        let back = Diagram::from_svg(&svg).unwrap();
        assert!(back == d && back.to_svg(COLORS[0]) == svg);
        let mut plain = d.clone();
        plain.set_parent(a, None);
        plain.set_parent(frame, None);
        plain.shapes.retain(|s| !s.form.holds());
        assert!(!Diagram::source_of(&plain.to_svg(COLORS[0])).unwrap().contains("\nin "));
        assert!(Diagram::source_of(&plain.to_svg(COLORS[0])).unwrap().contains("version 2\n"));
        let svg = file(
            "version 5\nshape 1 rect 0 0 10 10 0 0 0 \nshape 2 package 0 0 100 100 0 0 0 P\nin 1 2\nin 1 9\nin 2 2\nin x\n",
        );
        let d = Diagram::from_svg(&svg).unwrap();
        assert_eq!(d.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(d.shape(1).unwrap().parent, Some(2));
        assert_eq!(d.kept, ["in 1 9", "in 2 2", "in x"]);
    }

    #[test]
    fn a_state_machine_is_drawn_with_its_dots_and_its_guards() {
        let mut d = Diagram::blank();
        let start = d.add_shape(Form::Dot, 20., 40., 20., 20.);
        let red = d.add_shape(Form::Round, 100., 20., 120., 60.);
        d.shape_mut(red).unwrap().text = "Red\n---\nentry / stop()".into();
        let end = d.add_shape(Form::Final, 300., 40., 26., 26.);
        let fork = d.add_shape(Form::Bar, 100., 120., 90., 8.);
        let link = d.add_link(End::Shape(red), End::Shape(end), Head::Arrow, Route::Straight);
        d.link_mut(link).unwrap().text = "timer [clear] / go()".into();
        d.add_link(End::Shape(red), End::Shape(red), Head::Arrow, Route::Elbow);
        let _ = (start, fork);
        let svg = d.to_svg(COLORS[0]);
        assert!(Diagram::source_of(&svg).unwrap().trim_start().starts_with("version 6\n"), "{svg}");
        let paths: Vec<&str> = svg.lines().filter(|l| l.starts_with("<path")).collect();
        assert_eq!(
            paths.iter().filter(|p| p.contains("fill=\"#7d8590\"") && !p.contains("fill-opacity")).count(),
            3,
            "{svg}"
        );
        assert!(
            svg.contains("<tspan font-style=\"italic\">[clear]</tspan>")
                && svg.contains(">timer </tspan>")
                && svg.contains("> / go()</tspan>"),
            "{svg}"
        );
        let back = Diagram::from_svg(&svg).unwrap();
        assert!(back == d && back.to_svg(COLORS[0]) == svg);
        d.rich = false;
        assert!(d.to_svg(COLORS[0]).contains(">timer [clear] / go()</text>"));
    }

    #[test]
    fn a_sequence_diagram_is_written_with_its_bars_and_its_numbers() {
        let template = crate::library::templates()
            .into_iter()
            .find(|t| t.name == crate::lang::tr("Sequence diagram", "Sequence diagram"))
            .unwrap();
        let mut d = (template.make)();
        let svg = d.to_svg(COLORS[0]);
        let source = Diagram::source_of(&svg).unwrap();
        assert!(
            source.trim_start().starts_with("version 7\nrich 1\n")
                && source.contains(" l1 l2 ")
                && source.contains("shape 1 lifeline "),
            "{source}"
        );
        let paths: Vec<&str> = svg.lines().filter(|l| l.starts_with("<path")).collect();
        assert_eq!(paths.iter().filter(|p| p.contains("stroke-dasharray") && p.contains("fill-opacity")).count(), 0);
        assert!(paths.iter().filter(|p| p.contains("fill-opacity=\"0.15\"")).count() >= 3, "{svg}");
        assert!(!svg.contains(">1: login") && !source.contains("numbered"));
        d.numbered = true;
        let numbered = d.to_svg(COLORS[0]);
        assert!(
            numbered.contains(">1: login(user, password)</text>") && numbered.contains(">5: token</text>"),
            "{numbered}"
        );
        assert!(Diagram::source_of(&numbered).unwrap().trim_start().starts_with("version 7\nrich 1\nnumbered 1\n"));
        assert_eq!(d.links[0].text, "login(user, password)");
        let back = Diagram::from_svg(&numbered).unwrap();
        assert!(back == d && back.to_svg(COLORS[0]) == numbered);
        d.link_mut(d.links[1].id).unwrap().text.clear();
        assert_eq!(d.shown_text(&d.links[1].clone()), "2");
        let plain = Diagram::blank();
        assert!(!plain.to_svg(COLORS[0]).contains("fill-opacity"));
    }

    #[test]
    fn combined_fragments_are_written_nested_and_a_damaged_file_loses_only_the_line() {
        let template = crate::library::templates()
            .into_iter()
            .find(|t| t.name == crate::lang::tr("Sequence diagram", "Sequence diagram"))
            .unwrap();
        let mut d = (template.make)();
        let m = d.messages();
        let outer = d.wrap(&[m[1], m[2], m[3]], "alt\n[ok]\n[else]").unwrap();
        let inner = d.wrap(&[m[1], m[2]], "loop\n[n]").unwrap();
        d.link_mut(m[3]).unwrap().operand = 1;
        let svg = d.to_svg(COLORS[0]);
        let source = Diagram::source_of(&svg).unwrap();
        assert!(source.trim_start().starts_with("version 8\n"), "{source}");
        assert!(
            source.contains(&format!("in {inner} {outer}\n"))
                && source.contains(&format!("held {} {inner} 0\n", m[1]))
                && source.contains(&format!("held {} {outer} 1\n", m[3])),
            "{source}"
        );
        let back = Diagram::from_svg(&svg).unwrap();
        assert!(back == d && back.to_svg(COLORS[0]) == svg);
        assert!(
            svg.contains(">alt</text>")
                && svg.lines().any(|l| l.starts_with("<path d=\"M") && l.contains("stroke-dasharray")),
            "{svg}"
        );
        let plain = (template.make)();
        assert!(Diagram::source_of(&plain.to_svg(COLORS[0])).unwrap().trim_start().starts_with("version 7\n"));
        for bad in [
            format!("held {} {} 0", m[0], d.shapes.iter().find(|s| s.form == Form::Lifeline).unwrap().id),
            format!("held {} 999 0", m[0]),
            format!("held {} {outer} 0 7", m[0]),
            format!("held {} {outer} x", m[0]),
            format!("held 999 {outer} 0"),
        ] {
            let damaged = svg.replacen("held ", &format!("{bad}\nheld "), 1);
            let read = Diagram::from_svg(&damaged).unwrap_or_else(|| panic!("{bad}"));
            assert!(read.link(m[0]).unwrap().holder.is_none(), "{bad}");
            assert!(read.kept.contains(&bad) && read.to_svg(COLORS[0]).contains(&bad), "{bad}");
        }
        let looped = svg.replace(&format!("in {inner} {outer}"), &format!("in {inner} {outer}\nin {outer} {inner}"));
        let read = Diagram::from_svg(&looped).unwrap();
        assert_eq!(read.layout().ys.len(), read.messages().len());
    }

    #[test]
    fn an_activity_diagram_asks_for_version_9_only_for_its_new_forms() {
        let template = crate::library::templates()
            .into_iter()
            .find(|t| t.name == crate::lang::tr("Activity diagram", "Activity diagram"))
            .unwrap();
        let activity = (template.make)();
        let svg = activity.to_svg(COLORS[0]);
        let source = Diagram::source_of(&svg).unwrap();
        assert!(
            source.trim_start().starts_with("version 9\n") && source.contains(" pin ") && source.contains("\nin "),
            "{source}"
        );
        let back = Diagram::from_svg(&svg).unwrap();
        assert!(back == activity && back.to_svg(COLORS[0]) == svg);
        let pin = back.shapes.iter().find(|s| s.form == Form::Pin).unwrap();
        let holder = back.shape(pin.parent.unwrap()).unwrap();
        assert_eq!(holder.form, Form::Round);
        assert_eq!(pin.center().0, holder.x + holder.w);
        let mut plain = Diagram::blank();
        plain.add_shape(Form::Bar, 0., 0., 90., 8.);
        plain.add_shape(Form::Lane, 0., 20., 100., 100.);
        assert!(Diagram::source_of(&plain.to_svg(COLORS[0])).unwrap().trim_start().starts_with("version 6\n"));
        let mut held = Diagram::blank();
        let (lane, dot) =
            (held.add_shape(Form::Lane, 0., 0., 100., 100.), held.add_shape(Form::Dot, 40., 40., 20., 20.));
        held.set_parent(dot, Some(lane));
        assert!(Diagram::source_of(&held.to_svg(COLORS[0])).unwrap().trim_start().starts_with("version 6\n"));
        for form in [Form::Behavior, Form::Pin, Form::Row] {
            let mut d = Diagram::blank();
            d.add_shape(form, 0., 0., 40., 40.);
            assert!(
                Diagram::source_of(&d.to_svg(COLORS[0])).unwrap().trim_start().starts_with("version 9\n"),
                "{form:?}"
            );
        }
        let damaged = svg.replacen("\nin ", "\nin 77 99\nin ", 1);
        let read = Diagram::from_svg(&damaged).unwrap();
        assert!(read.kept.contains(&"in 77 99".to_string()) && read.to_svg(COLORS[0]).contains("in 77 99"));
    }

    #[test]
    fn components_and_deployment_ask_for_version_10() {
        for name in [("Component diagram", "Component diagram"), ("Deployment diagram", "Deployment diagram")] {
            let template =
                crate::library::templates().into_iter().find(|t| t.name == crate::lang::tr(name.0, name.1)).unwrap();
            let d = (template.make)();
            let svg = d.to_svg(COLORS[0]);
            let source = Diagram::source_of(&svg).unwrap();
            assert!(source.trim_start().starts_with("version 10\n") || name.0 == "Component diagram", "{source}");
            let back = Diagram::from_svg(&svg).unwrap();
            assert!(back == d && back.to_svg(COLORS[0]) == svg, "{}", name.0);
        }
        for form in [Form::Component, Form::Node] {
            let mut d = Diagram::blank();
            d.add_shape(form, 0., 0., 40., 40.);
            assert!(
                Diagram::source_of(&d.to_svg(COLORS[0])).unwrap().trim_start().starts_with("version 10\n"),
                "{form:?}"
            );
        }
    }
}
