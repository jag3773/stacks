use super::*;

#[derive(PartialEq)]
pub(super) struct LayoutKey {
    pub(super) version: u64,
    pub(super) width: u32,
    pub(super) size: u32,
    pub(super) cursor: usize,
    pub(super) marked: Option<Range<usize>>,
    pub(super) front: (front::Shown, u32),
}

#[derive(Clone, Copy)]
pub(super) struct Damage {
    pub(super) old_len: usize,
    pub(super) prefix: usize,
    pub(super) suffix: usize,
}

pub(super) struct Laid {
    pub(super) epoch: u64,
    pub(super) width: u32,
    pub(super) room: u32,
    pub(super) size: u32,
    pub(super) len: usize,
    pub(super) cursor: usize,
    pub(super) fences: usize,
    pub(super) dollars: usize,
    pub(super) meta: usize,
    pub(super) front: front::Shown,
}

pub(super) struct Region {
    pub(super) old: Range<usize>,
    pub(super) start: usize,
    pub(super) stop: usize,
    pub(super) big: Option<(Rc<grid::Geometry>, usize, usize)>,
    pub(super) check: bool,
}

pub(super) struct Plan {
    pub(super) regions: Vec<Region>,
    pub(super) fences: usize,
    pub(super) dollars: usize,
    pub(super) after: usize,
    pub(super) delta: isize,
}

pub(super) fn reuse(
    old: &mut std::vec::IntoIter<Row>,
    count: usize,
    delta: isize,
    y: &mut Pixels,
    rows: &mut Vec<Row>,
) {
    let mut by = None;
    for mut row in old.by_ref().take(count) {
        let by = *by.get_or_insert(*y - row.y);
        row.start = (row.start as isize + delta) as usize;
        row.y += by;
        *y = row.y + row.height;
        rows.push(row);
    }
}

pub(super) struct BigBlock {
    pub(super) rows: Range<usize>,
    pub(super) geom: Rc<grid::Geometry>,
    pub(super) mat: Vec<Range<usize>>,
    pub(super) rescan: bool,
}

impl Editor {
    #[cfg(test)]
    pub fn layouts(&self) -> (usize, usize, usize) {
        self.counts
    }

    pub(super) fn plan(&self, width: Pixels, room: Pixels, cursor: usize) -> Option<Plan> {
        let laid = self.laid.as_ref()?;
        let (rows, len) = (&self.rows, self.content.len());
        if laid.epoch != self.epoch
            || laid.width != f32::from(width).to_bits()
            || laid.room != f32::from(room).to_bits()
            || laid.size != self.theme.size.to_bits()
            || laid.front != self.front.shown
            || laid.dollars > 0
            || self.marked.is_some()
            || self.loading
            || rows.is_empty()
            || self.force_full
        {
            return None;
        }
        let meta = md::front_matter(&self.content);
        if meta != laid.meta || self.dmg.is_some_and(|d| d.prefix < meta) {
            return None;
        }
        let (p, q, delta) = match self.dmg {
            Some(d) => {
                let (prefix, suffix) = (d.prefix.min(laid.len), d.suffix.min(laid.len));
                if d.old_len != laid.len || prefix + suffix > laid.len || prefix + suffix > len {
                    return None;
                }
                (prefix, laid.len - suffix, len as isize - laid.len as isize)
            }
            None if len == laid.len => (0, 0, 0),
            None => return None,
        };
        let n = rows.len();
        let at = |pos: usize| rows.partition_point(|r| r.start <= pos).saturating_sub(1);
        let mut dirty: Vec<Range<usize>> = Vec::new();
        if self.dmg.is_some() {
            let lo = rows.partition_point(|r| r.start + r.len < p);
            let hi = rows.partition_point(|r| r.start <= q + 1);
            dirty.push(lo.min(n - 1)..hi.max(lo + 1).min(n));
        }
        let now = if cursor <= p {
            cursor
        } else if (cursor as isize - delta) as usize >= q && cursor as isize - delta >= 0 {
            (cursor as isize - delta) as usize
        } else {
            p
        };
        for c in [laid.cursor.min(laid.len), now.min(laid.len)] {
            dirty.push(at(c)..at(c) + 1);
        }
        let block_of = |i: usize| -> Range<usize> {
            if let Some(b) = self.big.iter().find(|b| b.rows.contains(&i)) {
                return b.rows.clone();
            }
            let (mut a, mut z) = (i, i + 1);
            while a > 0 && rows[a - 1].kind == Kind::Table {
                a -= 1;
            }
            while z < n && rows[z].kind == Kind::Table {
                z += 1;
            }
            a..z
        };
        let big_of = |i: usize| self.big.iter().find(|b| b.rows.contains(&i));
        let touched = self.dmg.is_some();
        let bounds = |r: &Range<usize>| {
            let (first, last) = (&rows[r.start], &rows[r.end - 1]);
            let start = if first.start <= p { first.start } else { (first.start as isize + delta) as usize };
            let end = last.start + last.len;
            let stop = if touched && end >= q { (end as isize + delta) as usize } else { end };
            (start, stop)
        };
        loop {
            dirty.sort_by_key(|r| r.start);
            let mut merged: Vec<Range<usize>> = Vec::new();
            for r in dirty.drain(..) {
                match merged.last_mut() {
                    Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                    _ => merged.push(r),
                }
            }
            let mut grown = false;
            for r in merged.iter_mut() {
                let before = r.clone();
                let whole = |r: &mut Range<usize>, block: Range<usize>| {
                    r.start = r.start.min(block.start);
                    r.end = r.end.max(block.end);
                };
                for i in before.clone() {
                    match rows[i].kind {
                        Kind::Code | Kind::Fence => return None,
                        Kind::Table => match big_of(i) {
                            Some(b) if i + 1 < b.rows.end => {}
                            _ => whole(r, block_of(i)),
                        },
                        _ => {}
                    }
                }
                let inside = |i: usize, j: usize| big_of(i).is_some_and(|b| b.rows.contains(&j) && i + 1 < b.rows.end);
                if r.start > 0 && rows[r.start - 1].kind == Kind::Table && !inside(r.start, r.start - 1) {
                    whole(r, block_of(r.start - 1));
                }
                let (start, stop) = bounds(r);
                if start > stop || stop > len {
                    return None;
                }
                let text = &self.content[start..stop];
                let last = text.rsplit('\n').next().unwrap_or("");
                if r.end < n && rows[r.end].kind == Kind::Table && md::is_table_line(last) && !inside(r.end - 1, r.end)
                {
                    whole(r, block_of(r.end));
                }
                if r.start > 0 && rows[r.start - 1].kind == Kind::Quote {
                    r.start -= 1;
                }
                if r.end < n && rows[r.end].kind == Kind::Quote {
                    r.end += 1;
                }
                while r.start > 0 && rows[r.start].kind == Kind::Quote && rows[r.start - 1].kind == Kind::Quote {
                    r.start -= 1;
                }
                while r.end < n && rows[r.end - 1].kind == Kind::Quote && rows[r.end].kind == Kind::Quote {
                    r.end += 1;
                }
                if r.end < n
                    && (rows[r.end - 1].kind == Kind::Table || md::is_table_line(last))
                    && rows[r.end].kind != Kind::Table
                {
                    r.end += 1;
                }
                grown |= *r != before;
            }
            dirty = merged;
            if !grown {
                break;
            }
        }
        let mut regions = Vec::new();
        for r in dirty {
            let (start, stop) = bounds(&r);
            let block = big_of(r.start).filter(|b| r.end < b.rows.end);
            let big = block.map(|b| (b.geom.clone(), r.start - b.rows.start, rows[b.rows.start].start));
            let check = block.is_some_and(|b| r.start < b.rows.start + grid::SAMPLE);
            if start > stop || stop > len || (stop < len && self.content.as_bytes()[stop] != b'\n') {
                return None;
            }
            let mut lines = 0;
            for l in self.content[start..stop].split('\n') {
                lines += 1;
                if md::is_fence(l) || l.trim() == "$$" || (big.is_some() && !md::is_table_line(l)) {
                    return None;
                }
            }
            if let Some(b) = block.filter(|_| big.is_some())
                && b.rows.len() + lines <= r.len() + grid::BIG
            {
                return None;
            }
            regions.push(Region { old: r, start, stop, big, check });
        }
        Some(Plan {
            regions,
            fences: laid.fences,
            dollars: laid.dollars,
            after: if touched { q } else { usize::MAX },
            delta,
        })
    }

    #[cfg(test)]
    #[allow(clippy::type_complexity)]
    pub(super) fn signature(&self) -> Vec<(usize, usize, i64, i64, i64, bool, Kind, i64, (bool, bool))> {
        let px = |v: Pixels| (f32::from(v) * 100.).round() as i64;
        self.rows
            .iter()
            .map(|r| (r.start, r.len, px(r.y), px(r.height), px(r.pad), r.opens, r.kind, px(r.gap), (r.head, r.foot)))
            .collect()
    }

    pub(super) fn layout(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let pictures = std::mem::replace(&mut self.pictures, crate::ui::pictures::changes(cx));
        if self.embeds.poll() || pictures != self.pictures {
            self.epoch += 1;
            self.laid_out = None;
        }
        let key = LayoutKey {
            version: self.version,
            width: f32::from(bounds.size.width).to_bits(),
            size: self.theme.size.to_bits(),
            cursor: self.cursor(),
            marked: self.marked.clone(),
            front: self.front.key(),
        };
        if self.laid_out.as_ref() != Some(&key) {
            self.laid_out = None;
            self.relayout(bounds, window, cx);
            #[cfg(test)]
            if self.compare && !self.force_full {
                let reused = self.signature();
                let mut i = 0;
                while i < self.rows.len() {
                    let n = self.rows[i..].iter().take_while(|r| r.kind == Kind::Table).count();
                    if n > 0 {
                        let registered = self.big.iter().any(|b| b.rows == (i..i + n));
                        assert_eq!(
                            registered,
                            n > grid::BIG,
                            "table of {n} lines at line {i}, register {:?}",
                            self.big.iter().map(|b| b.rows.clone()).collect::<Vec<_>>()
                        );
                    }
                    i += n.max(1);
                }
                let counts = self.counts;
                self.laid = None;
                self.big.clear();
                self.force_full = true;
                self.relayout(bounds, window, cx);
                self.force_full = false;
                self.counts = counts;
                assert_eq!(reused.len(), self.rows.len(), "number of lines");
                let near = |a: i64, b: i64| (a - b).abs() <= 20;
                for (i, (a, b)) in reused.iter().zip(self.signature()).enumerate() {
                    assert!(
                        a.0 == b.0
                            && a.1 == b.1
                            && near(a.2, b.2)
                            && near(a.3, b.3)
                            && near(a.4, b.4)
                            && a.5 == b.5
                            && a.6 == b.6
                            && near(a.7, b.7)
                            && a.8 == b.8,
                        "line {i}: {a:?} against {b:?}"
                    );
                }
            }
            self.laid_out = (!self.loading).then_some(key);
        }
        self.place(bounds, window, cx);
    }

    pub(super) fn relayout(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let t = self.theme;
        let cursor = self.cursor();
        let width = frame::text_width(&t, bounds.size.width);
        let room = table_room(t.wide, bounds.size.width, width);
        let text_system = window.text_system().clone();
        let plan = self.plan(width, room, cursor).filter(|plan| {
            plan.regions.iter().filter(|r| r.check).all(|r| {
                let Some((geom, _, start)) = &r.big else { return true };
                let lines: Vec<(usize, &str)> = self.content[*start..]
                    .split('\n')
                    .scan(*start, |at, l| {
                        let line = (*at, l);
                        *at += l.len() + 1;
                        Some(line)
                    })
                    .take(grid::SAMPLE)
                    .collect();
                let look = grid::Look { theme: &t, style: 0 };
                lines.iter().all(|(_, l)| md::is_table_line(l))
                    && grid::geometry(&mut grid::Cache::default(), &text_system, &look, room, &lines).same(geom)
            })
        });
        let (mut fences, mut dollars) = match &plan {
            Some(plan) => (plan.fences, plan.dollars),
            None => md::count_fences_and_dollars(&self.content),
        };
        let (fences0, dollars0) = (fences, dollars);
        let typed = self.line_range(cursor);
        let orphan = (plan.is_none()
            && fences % 2 == 1
            && md::is_fence(&self.content[typed.clone()])
            && self.content.is_char_boundary(self.edited_at)
            && self.line_range(self.edited_at) == typed)
            .then_some(typed.start);
        fences -= orphan.is_some() as usize;
        let has_unequal = text_system.advance(text_system.resolve_font(&font(t.sans)), px(16.), '≠').is_ok();
        let mut lang = String::new();
        let (rgb, hex) = (crate::ui::theme::rgb8, crate::ui::theme::hex);
        let look = crate::ui::theme::look(&t);
        let key = |kind: u8, source: &str| {
            let (mut hasher, mut family) = (Fast::default(), Fast::default());
            (kind, source, &look.bg, &look.fill, &look.text, &look.line, &look.font, t.size.to_bits())
                .hash(&mut hasher);
            (kind, source).hash(&mut family);
            (hasher.finish(), family.finish())
        };
        let style = {
            let mut hasher = Fast::default();
            (key(0, "").0, hex(t.accent), t.mono, has_unequal).hash(&mut hasher);
            hasher.finish()
        };
        let job = {
            let (room, density, bg) = (f32::from(t.page.measure(t.size)), window.scale_factor(), rgb(t.bg));
            move |(key, family): (u64, u64), make: Arc<dyn Fn() -> Option<String> + Send + Sync>| Job {
                key,
                family,
                make,
                room,
                density,
                bg,
                fonts: (t.sans, t.mono),
            }
        };
        let vector = |figure: Option<figure::Figure>| {
            Some(figure.map(|(svg, w, h)| {
                (Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())), size(px(w), px(h)))
            }))
        };
        let mut cells = std::mem::take(&mut self.cells);
        cells.next_frame();
        let mut embeds = std::mem::take(&mut self.embeds);
        let mut pending: VecDeque<Option<Rc<TableRow>>> = VecDeque::new();
        let empty = Rc::new(Shaped { line: None, lead: None, subs: Vec::new(), formula: None, picture: None });
        let mut shaped = std::mem::take(&mut self.shaped);
        self.frame = self.frame.wrapping_add(1);
        let frame = self.frame;
        let mut old = std::mem::take(&mut self.figures);
        let (mut waiting, before) = (Vec::new(), std::mem::take(&mut self.waiting));
        let mut kept = FastMap::default();
        let mut block: Option<(usize, String)> = None;
        let marked = self.marked.clone();
        let mut rows = Vec::with_capacity(self.rows.len() + 16);
        let mut y = px(0.);
        let mut offset;
        let mut in_code = false;
        let meta = md::front_matter(&self.content);
        let carded = self.front.shown == front::Shown::Card;
        let tint_of = |label: &str| Hsla { h: crate::ui::theme::callout_hue(label), s: 0.7, l: 0.5, a: 1. };
        let mut tint;
        let mut loading = false;
        let mut big: Vec<BigBlock> = Vec::new();
        let text_len = self.content.len();
        let incremental = plan.is_some();
        #[cfg(test)]
        {
            self.counts.0 += !incremental as usize;
            self.counts.1 += incremental as usize;
        }
        #[cfg(test)]
        if let Some(plan) = &plan {
            self.counts.2 += plan.regions.iter().any(|r| r.big.is_some()) as usize;
        }
        let (old_total, old_big) = (self.rows.len(), std::mem::take(&mut self.big));
        let mut old_rows = std::mem::take(&mut self.rows).into_iter();
        let (after, delta) = plan.as_ref().map_or((usize::MAX, 0), |p| (p.after, p.delta));
        let regions = plan.map_or_else(
            || vec![Region { old: 0..0, start: 0, stop: text_len, big: None, check: false }],
            |p| p.regions,
        );
        let mut carried: Vec<(Rc<grid::Geometry>, usize)> = Vec::new();
        let mut next_old = 0;
        let mut regions = regions.into_iter();
        let keep = |upto: usize,
                    next_old: &mut usize,
                    old_rows: &mut std::vec::IntoIter<Row>,
                    y: &mut Pixels,
                    rows: &mut Vec<Row>,
                    carried: &mut Vec<(Rc<grid::Geometry>, usize)>| {
            let count = upto - *next_old;
            let shift = if old_rows.as_slice().first().is_some_and(|r| r.start > after) { delta } else { 0 };
            carried.extend(
                old_big
                    .iter()
                    .filter(|b| (*next_old..upto).contains(&b.rows.start))
                    .map(|b| (b.geom.clone(), rows.len() + b.rows.start - *next_old)),
            );
            reuse(old_rows, count, shift, y, rows);
            *next_old = upto;
        };
        while let Some(region) = {
            let next = regions.next();
            if incremental {
                keep(
                    next.as_ref().map_or(old_total, |r| r.old.start),
                    &mut next_old,
                    &mut old_rows,
                    &mut y,
                    &mut rows,
                    &mut carried,
                );
            }
            next
        } {
            old_rows.by_ref().take(region.old.len()).for_each(drop);
            next_old = region.old.end;
            offset = region.start;
            tint = None;
            let first_new = rows.len();
            if let Some((geom, 0, _)) = &region.big {
                carried.push((geom.clone(), first_new));
            }
            while offset <= region.stop {
                let line = &self.content[offset..self.content[offset..].find('\n').map_or(text_len, |i| offset + i)];
                if let Some((geom, rank, _)) = &region.big {
                    let (pad, height) = geom.metrics(rank + rows.len() - first_new, false, grid::line_height(&t));
                    rows.push(Row {
                        start: offset,
                        len: line.len(),
                        y,
                        pad,
                        lh: grid::line_height(&t),
                        height,
                        kind: Kind::Table,
                        shaped: empty.clone(),
                        image: None,
                        enlarge: None,
                        opens: false,
                        gap: px(0.),
                        head: false,
                        foot: false,
                        tint: None,
                        dx: px(0.),
                        grid: None,
                        embed: None,
                        card: px(0.),
                        broken: None,
                    });
                    y += height;
                    offset += line.len() + 1;
                    continue;
                }
                let (mut kind, mut marker) = if offset < meta { (Kind::Meta, 0) } else { md::classify(line, in_code) };
                let mut opens = false;
                let mut drawing = None;
                let mut broken = None;
                let mut enlarge = None;
                let was_in_code = in_code;
                if kind == Kind::Fence && orphan != Some(offset) {
                    opens = !in_code && fences > 1;
                    in_code = opens;
                    fences -= 1;
                    if opens {
                        lang = line.trim_start()[3..].trim().to_lowercase();
                        block = md::is_mermaid_fence(line).then(|| (offset, String::new()));
                    } else if let Some((start, source)) = block.take() {
                        let editing = (start..=offset + line.len()).contains(&cursor);
                        let (k, look) = (key(0, &source), look.clone());
                        drawing = cached(&mut old, &mut kept, k, editing, || {
                            drawn(
                                job(k, Arc::new(move || figure::mermaid(&source, &look).ok())),
                                &before,
                                &mut waiting,
                                window,
                                cx,
                            )
                        });
                        broken = failed(&kept, k.0).then(|| tr("Unreadable figure", "Figure illisible"));
                    }
                }
                let code = matches!(kind, Kind::Code | Kind::Fence | Kind::Meta);
                let mut math = false;
                if kind == Kind::Code {
                    if let Some((_, source)) = &mut block {
                        source.push_str(line);
                        source.push('\n');
                    }
                } else if !code && line.trim() == "$$" {
                    math = true;
                    dollars -= 1;
                    match block.take() {
                        Some((_, source)) => {
                            let k = key(1, &source);
                            drawing = cached(&mut old, &mut kept, k, false, || {
                                vector(figure::latex(&source, true, rgb(t.text), t.size * MATH_SCALE))
                            });
                            broken = failed(&kept, k.0).then(|| tr("Unreadable formula", "Formule illisible"));
                            enlarge = drawing.is_some().then_some(Source::Formula(source, true));
                        }
                        None if dollars > 0 => block = Some((offset, String::new())),
                        None => {}
                    }
                } else if !code && let Some((_, source)) = &mut block {
                    math = true;
                    source.push_str(line);
                    source.push('\n');
                }
                if math {
                    (kind, marker) = (Kind::Para, 0);
                }
                let own_tint = (kind == Kind::Quote).then(|| md::callout(line)).flatten().map(|r| tint_of(&line[r]));
                tint = own_tint.or(tint).filter(|_| kind == Kind::Quote);
                let tinted = tint.is_some();
                let last: Option<&mut Row> = rows.last_mut();
                let after_table = last.as_ref().is_some_and(|r| r.kind == Kind::Table);
                let header = kind == Kind::Table && !after_table;
                if header {
                    let mut at = offset;
                    let block: Vec<(usize, &str)> = self.content[offset..]
                        .split('\n')
                        .take_while(|l| md::is_table_line(l))
                        .map(|l| {
                            at += l.len() + 1;
                            (at - l.len() - 1, l)
                        })
                        .collect();
                    if block.len() > grid::BIG {
                        let look = grid::Look { theme: &t, style };
                        let geom =
                            Rc::new(grid::geometry(&mut cells, &text_system, &look, room, &block[..grid::SAMPLE]));
                        let (first, n, lh) = (rows.len(), block.len(), grid::line_height(&t));
                        for (k, &(at, text)) in block.iter().enumerate() {
                            let (pad, height) = geom.metrics(k, k + 1 == n, lh);
                            rows.push(Row {
                                start: at,
                                len: text.len(),
                                y,
                                pad,
                                lh,
                                height,
                                kind: Kind::Table,
                                shaped: empty.clone(),
                                image: None,
                                enlarge: None,
                                opens: false,
                                gap: px(0.),
                                head: false,
                                foot: false,
                                tint: None,
                                dx: px(0.),
                                grid: None,
                                embed: None,
                                card: px(0.),
                                broken: None,
                            });
                            y += height;
                        }
                        big.push(BigBlock { rows: first..first + n, geom, mat: Vec::new(), rescan: false });
                        offset = block[n - 1].0 + block[n - 1].1.len() + 1;
                        continue;
                    }
                    let look = grid::Look { theme: &t, style };
                    pending = grid::build(&mut cells, &text_system, &look, room, &block, cursor, marked.as_ref())
                        .iter()
                        .cloned()
                        .collect();
                }
                let grid_row = if kind == Kind::Table { pending.pop_front().flatten() } else { None };
                if kind != Kind::Table
                    && after_table
                    && let Some(last) = last
                {
                    last.gap = TABLE_GAP;
                    last.height += TABLE_GAP;
                    y += TABLE_GAP;
                }
                let (font_size, pad) = match kind {
                    Kind::Heading(1) => (px(31.), px(24.)),
                    Kind::Heading(2) => (px(23.), px(24.)),
                    Kind::Heading(3) => (px(19.), px(16.)),
                    Kind::Heading(4) => (px(17.), px(16.)),
                    Kind::Heading(_) => (px(16.), px(16.)),
                    Kind::Code | Kind::Fence | Kind::Table | Kind::Meta => (px(14.), px(0.)),
                    _ => (px(16.), px(0.)),
                };
                let font_size = font_size * (t.size / 16.);
                let pad = if offset == 0 || carded && offset == meta { px(0.) } else { pad * (t.size / 16.) };

                let has_cursor = (offset..=offset + line.len()).contains(&cursor);
                let composed = marked.clone().filter(|m| m.start <= offset + line.len() && m.end >= offset);
                let id = {
                    let near = composed.as_ref().map(|m| (m.start.wrapping_sub(offset), m.end.wrapping_sub(offset)));
                    let lang = (kind == Kind::Code).then_some(&lang);
                    let mut hasher = Fast::default();
                    (
                        style,
                        line,
                        kind,
                        marker,
                        math,
                        lang,
                        has_cursor,
                        near,
                        f32::from(width).to_bits(),
                        f32::from(room).to_bits(),
                        header,
                        tinted,
                    )
                        .hash(&mut hasher);
                    hasher.finish()
                };
                let lh = (font_size * if matches!(kind, Kind::Heading(_)) { 1.35 } else { 1.65 }).round();
                let made = if grid_row.is_some() {
                    empty.clone()
                } else {
                    cached_shape(&mut shaped, id, frame, || {
                        let mut formula = None;
                        let mut flags = vec![0u16; line.len()];
                        let list = matches!(kind, Kind::Bullet | Kind::Ordered | Kind::Task(_));
                        flags[..marker].fill(if list { md::MARK } else { md::DIM });
                        if kind == Kind::Meta {
                            flags.fill(md::DIM | md::QUIET);
                        } else if math {
                            flags.fill(if line.trim() == "$$" { md::DIM } else { md::CODE });
                        } else if kind == Kind::Code {
                            if !matches!(lang.as_str(), "" | "text" | "txt" | "plain" | "mermaid") {
                                md::code(line, &lang, &mut flags);
                            }
                        } else if !code && kind != Kind::Rule {
                            md::inline(line, marker, &mut flags);
                            if let Some((range, source, display)) = md::math(line)
                                && range.start >= marker
                                && flags[range.start] & md::CODE == 0
                            {
                                flags[range].fill(md::CODE);
                                formula = Some((source.to_string(), display));
                            }
                        }
                        if kind == Kind::Task(true) {
                            flags[marker..].iter_mut().for_each(|f| *f |= md::STRIKE | md::DIM);
                            if let Some(at) = line[..marker].find('[') {
                                flags[at..(at + 3).min(marker)].iter_mut().for_each(|f| *f |= md::BOLD);
                            }
                        }
                        if let Some(label) = md::callout(line).filter(|_| own_tint.is_some()) {
                            let (open, close) = (label.start + 2, label.end - 1);
                            flags[label.clone()].fill(md::DIM);
                            flags[open..close].fill(md::MARK);
                        }
                        if kind == Kind::Table {
                            if header {
                                flags.iter_mut().for_each(|f| *f |= md::BOLD);
                            }
                            md::bars(line).into_iter().for_each(|bar| flags[bar] = md::DIM);
                            if line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                                flags.fill(md::DIM);
                            }
                        }
                        let picture = (!code).then(|| md::image(line)).flatten().inspect(|image| {
                            flags[image.range.clone()].iter_mut().for_each(|f| *f |= md::DIM);
                        });
                        let mut signs = if code || has_cursor || matches!(kind, Kind::Rule | Kind::Table) {
                            Vec::new()
                        } else {
                            md::symbols(line, marker, &flags)
                        };
                        signs.retain(|(_, _, sign)| has_unequal || *sign != "≠");
                        let mut shown = Cow::Borrowed(line);
                        let mut subs = Vec::new();
                        if !signs.is_empty() {
                            let (mut text, mut styles, mut done) = (String::new(), Vec::new(), 0);
                            for (at, len, sign) in signs {
                                text.push_str(&line[done..at]);
                                styles.extend_from_slice(&flags[done..at]);
                                text.push_str(sign);
                                styles.resize(text.len(), flags[at]);
                                subs.push((at, len, sign.len()));
                                done = at + len;
                            }
                            text.push_str(&line[done..]);
                            styles.extend_from_slice(&flags[done..]);
                            shown = Cow::Owned(text);
                            flags = styles;
                        }
                        let is_marked = |i: usize| composed.as_ref().is_some_and(|m| m.contains(&(offset + i)));

                        let style = RunStyle {
                            heading: matches!(kind, Kind::Heading(_)),
                            soft: kind == Kind::Heading(6),
                            italic: kind == Kind::Quote && !tinted,
                            mono: code || kind == Kind::Table,
                            tint: own_tint,
                        };
                        let cut = if matches!(kind, Kind::Heading(_)) { marker } else { 0 };
                        let runs = text_runs(&t, &shown[cut..], &flags[cut..], |i| is_marked(i + cut), &style);
                        let shape = |text: &str, size: Pixels, runs: &[TextRun], wrap: Option<Pixels>| {
                            window
                                .text_system()
                                .shape_text(text.to_string().into(), size, runs, wrap, None)
                                .ok()
                                .and_then(|lines| lines.into_iter().next())
                        };
                        let marker_style =
                            RunStyle { heading: false, soft: false, italic: false, mono: false, tint: None };
                        let mut lead = (cut > 0)
                            .then(|| {
                                shape(
                                    &shown[..cut],
                                    px(t.size),
                                    &text_runs(&t, &shown[..cut], &flags[..cut], is_marked, &marker_style),
                                    None,
                                )
                            })
                            .flatten()
                            .map(|line| Lead {
                                width: line.position_for_index(cut, lh).map_or(px(0.), |p| p.x),
                                line,
                                len: cut,
                                dy: px(0.),
                            });
                        let wrap = (kind != Kind::Table).then(|| width - lead.as_ref().map_or(px(0.), |l| l.width));
                        let line = shape(&shown[cut..], font_size, &runs, wrap);
                        if let Some(lead) = &mut lead {
                            let probe = if shown[cut..].is_empty() {
                                shape("x", font_size, &text_runs(&t, "x", &[0], |_| false, &style), None)
                            } else {
                                None
                            };
                            if let Some(title) = probe.as_ref().or(line.as_ref()) {
                                let baseline = |l: &WrappedLine| (lh - (l.ascent() + l.descent())) / 2. + l.ascent();
                                lead.dy = baseline(title) - baseline(&lead.line);
                            }
                        }
                        Rc::new(Shaped { line, lead, subs, formula, picture })
                    })
                };
                if let Some((source, display)) = &made.formula {
                    drawing = cached(&mut old, &mut kept, key(1 + *display as u8, source), false, || {
                        vector(figure::latex(source, *display, rgb(t.text), t.size * MATH_SCALE))
                    });
                }
                let file = made.picture.as_ref().and_then(|p| find_picture(&self.dirs, &self.vault.images, &p.path));
                let has_file = file.is_some();
                file.iter().for_each(|file| crate::ui::pictures::seen(file, cx));
                let asked = made.picture.as_ref().filter(|_| has_file).and_then(|p| p.size);
                let drawn_at = |w: f32, h: f32| {
                    let (w, h) = md::Size::drawn(asked, (w, h), width.into());
                    size(px(w), px(h))
                };
                let svg = file.as_ref().is_some_and(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")));
                enlarge = file
                    .as_ref()
                    .map(|f| if svg { Source::File(f.clone(), None) } else { Source::Raster(f.clone()) })
                    .or(enlarge)
                    .or_else(|| made.formula.clone().map(|(source, display)| Source::Formula(source, display)));
                if svg
                    && let Some(file) = &file
                    && let Ok(stamp) = fs::metadata(file).and_then(|m| m.modified())
                {
                    let (k, family) =
                        (key(3, &format!("{}{stamp:?}", file.display())).0, key(3, &file.display().to_string()).1);
                    let (path, ink, dark) = (file.clone(), crate::views::canvas::neutral(t), look.dark);
                    let own = cached(&mut old, &mut kept, (k, family), false, || {
                        let make = move || {
                            let text = fs::read_to_string(&path).ok()?;
                            Some(Diagram::from_svg(&text).map_or_else(|| svg::readable(&text, dark), |d| d.to_svg(ink)))
                        };
                        drawn(job((k, family), Arc::new(make)), &before, &mut waiting, window, cx)
                    });
                    broken = broken.or(failed(&kept, k).then(|| tr("Unreadable figure", "Figure illisible")));
                    drawing = own.or(drawing);
                }
                let image = file.filter(|_| drawing.is_none() && !svg).and_then(|file| {
                    let loaded = window.use_asset::<ImgResourceLoader>(&Resource::Path(file.into()), cx);
                    loading |= loaded.is_none();
                    let image = match loaded? {
                        Ok(image) => image,
                        Err(_) => {
                            broken = Some(tr("Unreadable image", "Image illisible"));
                            return None;
                        }
                    };
                    let natural = |d: gpui::DevicePixels| d.0 as f32;
                    let (w, h) = (natural(image.size(0).width), natural(image.size(0).height));
                    Some((image, drawn_at(w, h)))
                });
                let image = image.or_else(|| {
                    let (image, s) = drawing?;
                    let rendered = image.use_render_image(window, cx);
                    loading |= rendered.is_none();
                    let image = rendered?;
                    Some((image, drawn_at(s.width.into(), s.height.into())))
                });
                let enlarge = enlarge.filter(|_| image.is_some());
                let embed = (!code && !has_file && made.picture.is_some())
                    .then(|| logic::embed::parse(line))
                    .flatten()
                    .filter(|target| !vault::is_file_shown(Path::new(&target.note)))
                    .map(|target| Rc::new(embeds.row(&target, width, self, frame as u64, window, cx)));

                let text_height = made.line.as_ref().map_or(lh, |l| l.size(lh).height);
                let (head, foot) = match kind {
                    Kind::Fence => (!was_in_code, was_in_code || !opens),
                    Kind::Quote => {
                        let next = self
                            .content
                            .get(offset + line.len() + 1..)
                            .and_then(|rest| rest.split('\n').next())
                            .unwrap_or("");
                        (
                            own_tint.is_some() || !rows.last().is_some_and(|r| r.kind == Kind::Quote),
                            md::classify(next, false).0 != Kind::Quote || md::callout(next).is_some(),
                        )
                    }
                    _ => (false, false),
                };
                let room = if matches!(kind, Kind::Code | Kind::Fence) || tinted {
                    BLOCK_ROOM * (t.size / 16.)
                } else {
                    px(0.)
                };
                let (above, below) = (if head { room } else { px(0.) }, if foot { room } else { px(0.) });
                let (pad, lh, height) = match &grid_row {
                    Some(grid) => {
                        let lh = grid::line_height(&t);
                        (grid.pad(), lh, grid.height(lh))
                    }
                    None => (pad + above, lh, pad + above + text_height),
                };
                let row = Row {
                    start: offset,
                    len: line.len(),
                    y,
                    pad,
                    lh,
                    height,
                    kind,
                    shaped: made,
                    image,
                    enlarge,
                    opens,
                    gap: below,
                    head,
                    foot,
                    tint,
                    dx: px(0.),
                    grid: grid_row,
                    embed: None,
                    card: px(0.),
                    broken,
                };
                let height = row.height + row.image_height() + embed.as_ref().map_or(px(0.), |e| e.height()) + row.gap;
                rows.push(Row { height, embed, ..row });
                y += height;
                offset += line.len() + 1;
            }
        }
        if let Some(last) = rows.last_mut().filter(|r| r.kind == Kind::Table && r.gap == px(0.)) {
            last.gap = TABLE_GAP;
            last.height += TABLE_GAP;
            y += TABLE_GAP;
        }
        embeds.sweep(&rows, frame as u64);
        self.rows = rows;
        self.rows_revision = self.revision;
        loading |= embeds.loading(cx);
        self.embeds = embeds;
        for (geom, first) in carried {
            let end = first + self.rows[first..].iter().take_while(|r| r.kind == Kind::Table).count();
            big.push(BigBlock { rows: first..end, geom, mat: Vec::new(), rescan: true });
        }
        big.sort_by_key(|b| b.rows.start);
        self.big = big;
        self.big_style = style;
        self.total_y = y;
        self.seat_card();
        if incremental {
            kept.extend(old.drain());
        }
        for job in before {
            if !waiting.iter().any(|w| w.id() == job.id()) {
                cx.remove_asset::<Job>(&job);
            }
        }
        self.loading = loading || !waiting.is_empty();
        self.waiting = waiting;
        let used: Vec<u64> = kept.values().filter_map(|(_, d)| Some(d.as_ref()?.0.id())).collect();
        for (_, (_, drawing)) in old {
            if let Some((image, _)) = drawing.filter(|(image, _)| !used.contains(&image.id())) {
                if let Some(render) = image.clone().get_render_image(window, cx) {
                    window.drop_image(render).ok();
                }
                image.remove_asset(cx);
            }
        }
        self.figures = kept;
        self.dmg = None;
        self.laid = Some(Laid {
            epoch: self.epoch,
            width: f32::from(width).to_bits(),
            room: f32::from(room).to_bits(),
            size: t.size.to_bits(),
            len: text_len,
            cursor,
            fences: fences0,
            dollars: dollars0,
            meta,
            front: self.front.shown,
        });
        if shaped.len() > self.rows.len() * 2 + 256 {
            shaped.retain(|_, (_, used)| *used == frame);
        }
        self.shaped = shaped;
        self.cells = cells;
        self.width = width;
        self.room = room;
        self.opening = (0..self.rows.len()).filter(|&i| self.rows[i].opens).collect();
        self.table_meta.clear();
        let mut i = 0;
        while i < self.rows.len() {
            let n = self.rows[i..].iter().take_while(|r| r.kind == Kind::Table).count();
            if n > 0 {
                let wide = match self.big.iter().find(|b| b.rows.start == i) {
                    Some(block) => block.geom.total(),
                    None => self.rows[i..i + n].iter().map(Row::content_width).fold(px(0.), |a, b| a.max(b)),
                };
                let (first, last) = (&self.rows[i], &self.rows[i + n - 1]);
                self.table_meta.push(TableMeta { range: first.start..last.start + last.len, rows: i..i + n, wide });
            }
            i += n.max(1);
        }
    }

    pub(super) fn materialize(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        if self.big.is_empty() {
            return;
        }
        let (cursor, t) = (self.cursor(), self.theme);
        let at = self.row_at(cursor);
        let look = grid::Look { theme: &t, style: self.big_style };
        let (page, top) = (bounds.size.height, self.scroll_y - self.top);
        let (lo, hi) = (top - page * 2., top + page * 3.);
        let text_system = window.text_system().clone();
        let mut cells = std::mem::take(&mut self.cells);
        for b in 0..self.big.len() {
            let range = self.big[b].rows.clone();
            let n = range.len();
            let rows = &self.rows[range.clone()];
            let (from, to) = (rows.partition_point(|r| r.y + r.height < lo), rows.partition_point(|r| r.y <= hi));
            let mut want = vec![0..3.min(n), from..to.max(from)];
            if let Some(k) = at.filter(|c| range.contains(c)).map(|c| c - range.start) {
                want.push(k.saturating_sub(40)..(k + 41).min(n));
            }
            if want == self.big[b].mat && !self.big[b].rescan {
                continue;
            }
            let wanted = |k: usize| want.iter().any(|w| w.contains(&k));
            if std::mem::take(&mut self.big[b].rescan) {
                for k in (0..n).filter(|&k| !wanted(k)) {
                    self.rows[range.start + k].grid = None;
                }
            }
            for old in std::mem::take(&mut self.big[b].mat) {
                for k in old.filter(|&k| !wanted(k)) {
                    self.rows[range.start + k].grid = None;
                }
            }
            let geom = self.big[b].geom.clone();
            for k in want.iter().flat_map(|w| w.clone()) {
                let row = &mut self.rows[range.start + k];
                if row.grid.is_none() {
                    let text = &self.content[row.start..row.start + row.len];
                    let built = grid::big_row(
                        &mut cells,
                        &text_system,
                        &look,
                        &geom,
                        k,
                        k + 1 == n,
                        (row.start, text),
                        self.marked.as_ref(),
                    );
                    row.grid = Some(Rc::new(built));
                }
            }
            self.big[b].mat = want;
        }
        cells.trim(20_000);
        self.cells = cells;
    }

    pub(super) fn place(&mut self, bounds: Bounds<Pixels>, window: &mut Window, _: &mut App) {
        let reveal = std::mem::take(&mut self.reveal);
        let to_top = std::mem::take(&mut self.reveal_top);
        self.top = TOP + self.front.above();
        if reveal {
            let c = self.in_view();
            if let Some(r) = self.row_at(c) {
                let row = &self.rows[r];
                let top = self.top + row.y + row.pad + row.pos(c - row.start).y;
                let margin = px(24.);
                if to_top || top - self.scroll_y < margin {
                    self.scroll_y = top - margin;
                } else if top + row.lh - self.scroll_y > bounds.size.height - FOOTER - margin {
                    self.scroll_y = top + row.lh - bounds.size.height + FOOTER + margin;
                }
            }
        }
        let max_scroll = (self.top + self.total_y - bounds.size.height * 0.4).max(px(0.));
        self.scroll_y = self.scroll_y.max(px(0.)).min(max_scroll);
        self.origin =
            point(bounds.left() + (bounds.size.width - self.width) / 2., bounds.top() + self.top - self.scroll_y);
        self.viewport = bounds;
        self.materialize(bounds, window);
        if !self.readonly {
            self.view_hitbox = Some(window.insert_hitbox(bounds, HitboxBehavior::Normal));
            self.copy_hitboxes = self
                .opening
                .iter()
                .map(|&i| &self.rows[i])
                .map(|r| (r.start, window.insert_hitbox(self.copy_bounds(r), HitboxBehavior::Normal)))
                .collect();
            self.view_hitboxes = self
                .opening
                .iter()
                .map(|&i| &self.rows[i])
                .filter(|r| self.views(r))
                .map(|r| (r.start, window.insert_hitbox(self.view_bounds(r), HitboxBehavior::Normal)))
                .collect();
            self.big_hitboxes = self
                .rows
                .iter()
                .filter_map(|r| Some((r.start, window.insert_hitbox(self.big_bounds(r)?, HitboxBehavior::Normal))))
                .collect();
            let grid = self.grid.and_then(|_| self.popup_at(Self::grid_size()));
            self.grid_hitbox =
                grid.map(|at| window.insert_hitbox(Bounds::new(at, Self::grid_size()), HitboxBehavior::Normal));
        }
        self.frames(reveal, window);
    }

    pub(super) fn place_embedded(&mut self, origin: Point<Pixels>, clip: Bounds<Pixels>, window: &mut Window) {
        self.origin = origin;
        self.viewport = clip;
        self.scroll_y = px(0.);
        self.pointer = point(px(-1e5), px(-1e5));
        self.materialize(Bounds::new(origin, size(self.width, self.total_y)), window);
        self.frames(false, window);
    }

    fn frames(&mut self, reveal: bool, window: &mut Window) {
        let (cursor, width, room) = (self.cursor(), self.width, self.room);
        let scrolled = std::mem::take(&mut self.table_x);
        self.tables.clear();
        self.geos.clear();
        self.thumbs.clear();
        let starts: Vec<usize> = self.table_meta.iter().map(|m| m.range.start).collect();
        let marks = self.note_marks(&starts);
        for meta in &self.table_meta {
            let (start, end) = (meta.range.start, meta.range.end);
            let wide = meta.wide;
            let frame_w = wide.min(room);
            let overflow = (wide - room).max(px(0.));
            let lead = table_lead(self.theme.wide, frame_w, width);
            let mut dx = scrolled.get(&start).copied().unwrap_or_default().max(px(0.)).min(overflow);
            if reveal && (start..=end).contains(&cursor) {
                let at = self.row_at(cursor).unwrap_or(meta.rows.start).clamp(meta.rows.start, meta.rows.end - 1);
                let row = &self.rows[at];
                let x = row.pos(cursor - row.start).x + row.dx;
                let margin = px(24.);
                if x - dx < margin {
                    dx = x - margin;
                } else if x - dx > frame_w - margin {
                    dx = x - frame_w + margin;
                }
                dx = dx.max(px(0.)).min(overflow);
            }
            if overflow > px(0.) {
                self.table_x.insert(start, dx);
            }
            if self.rows[meta.rows.start].dx != dx + lead {
                self.rows[meta.rows.clone()].iter_mut().for_each(|r| r.dx = dx + lead);
            }
            let (first, last) = (&self.rows[meta.rows.start], &self.rows[meta.rows.end - 1]);
            let top = first.y + first.pad;
            let frame =
                Bounds::new(self.origin + point(-lead, top), size(frame_w, last.y + last.height - last.gap - top));
            if overflow > px(0.) {
                let thumb = (frame_w * (frame_w / wide)).max(px(24.));
                let at = (frame_w - thumb) * (dx / overflow);
                let bar = Bounds::new(point(frame.left() + at, frame.bottom() - px(5.)), size(thumb, px(3.)));
                self.thumbs.push(bar);
            }
            self.tables.push((start..end, frame));
            let big = self.big.iter().any(|b| b.rows.start == meta.rows.start);
            if let Some(grid) = first.grid.as_ref().filter(|_| !big) {
                let xs = grid.xs().iter().map(|x| frame.left() - dx + *x).collect();
                let drawn = |r: &&Row| !r.hidden() && !self.is_dash_row(&self.line_range(r.start));
                let lines = self.rows[meta.rows.clone()].iter().filter(drawn).map(|r| self.origin.y + r.y);
                let mut ys: Vec<Pixels> = std::iter::once(frame.top()).chain(lines.skip(1)).collect();
                ys.push(frame.bottom());
                self.geos.push(Geo { start, frame, xs, ys, notes: marks.get(&start).cloned().unwrap_or_default() });
            }
        }
        if self.readonly {
            return;
        }
        let bars = self.tables.iter().flat_map(|(_, frame)| plus_bars(*frame));
        self.table_hitboxes = bars.map(|bar| window.insert_hitbox(bar, HitboxBehavior::Normal)).collect();
        self.handles.hitboxes = self.handle_bounds().map(|(grip, plus)| {
            (
                window.insert_hitbox(grip, HitboxBehavior::Normal),
                plus.map(|plus| window.insert_hitbox(plus, HitboxBehavior::Normal)),
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::WindowAppearance;
    use logic::prefs::Prefs;

    fn pieces(text: &str, flag: u16, style: RunStyle) -> Vec<(String, bool, bool)> {
        let t = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (mut at, flags) = (0, vec![flag; text.len()]);
        text_runs(&t, text, &flags, |_| false, &style)
            .iter()
            .map(|r| {
                let piece = text[at..at + r.len].to_string();
                at += r.len;
                (piece, r.font.style == FontStyle::Italic, r.font.family == t.mono)
            })
            .collect()
    }

    fn plain() -> RunStyle {
        RunStyle { heading: false, soft: false, italic: false, mono: false, tint: None }
    }

    #[test]
    fn characters_missing_from_the_app_fonts_leave_the_italic_and_the_monospace() {
        let got = pieces("abc 中文 def", md::ITALIC, plain());
        assert_eq!(got, [("abc ".into(), true, false), ("中文".into(), false, false), (" def".into(), true, false)]);
        for (flag, style) in [(md::CODE, plain()), (0, RunStyle { mono: true, ..plain() })] {
            let got = pieces("a漢b", flag, style);
            assert_eq!(got, [("a".into(), false, true), ("漢".into(), false, false), ("b".into(), false, true)]);
        }
        assert_eq!(pieces("中", md::ITALIC, plain()), [("中".into(), false, false)]);
        assert_eq!(pieces("中a日", md::ITALIC, plain()).len(), 3);
        assert_eq!(pieces("かな한글𠀀", md::ITALIC, plain()), [("かな한글𠀀".into(), false, false)]);
        assert_eq!(
            pieces("引用 中", 0, RunStyle { italic: true, ..plain() }),
            [("引用".into(), false, false), (" ".into(), true, false), ("中".into(), false, false)]
        );
        assert_eq!(pieces("abc", md::ITALIC, plain()), [("abc".into(), true, false)]);
        assert_eq!(pieces("中文 abc", 0, plain()), [("中文 abc".into(), false, false)]);
        assert_eq!(pieces("", md::ITALIC, plain()), []);
    }
}
