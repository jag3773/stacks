//! Glyphs to pieces of text, cut where PDF.js's `getTextContent` cuts them. The plugin joins the pieces
//! with a space, so where one ends shows in the note. Horizontal writing, left to right.
// ponytail: right-to-left and vertical text come out in drawing order. PDF.js reorders them; that would
// be the next thing to port.

use unicode_normalization::UnicodeNormalization;

use crate::{TextItem, glyphs::Glyph};

// PDF.js's own limits, in font sizes.
/// Up to this, a gap is only letter spacing.
const TRACKING: f64 = 0.102;
const NOT_A_SPACE: f64 = 0.03;
/// Further back than this, the pen went to another place.
const BACKWARDS: f64 = -0.2;
/// The gaps that are one space.
const SPACE: std::ops::RangeInclusive<f64> = 0.102..=0.6;
const VERTICAL_SHIFT: f64 = 0.25;

/// JavaScript's `\s`, as in `library::js`.
fn is_space(c: char) -> bool {
    c == '\u{feff}' || c != '\u{85}' && c.is_whitespace()
}

pub fn items(glyphs: &[Glyph], view: &[f64; 4]) -> Vec<TextItem> {
    let mut s = Splitter::default();
    let mut font = None;
    for g in glyphs {
        if font != Some((g.font, g.size)) {
            s.flush();
            font = Some((g.font, g.size));
        }
        if g.text.chars().all(is_space) {
            s.remember(false);
        } else if s.advance_to(g, view) {
            s.draw(g);
        }
    }
    s.flush();
    s.items
}

#[derive(Default)]
struct Splitter {
    items: Vec<TextItem>,
    current: Option<TextItem>,
    /// The height of the last item, kept once it is closed, as PDF.js does.
    height: f64,
    /// The matrix of the last glyph and where it left the pen.
    pen: Option<[f64; 6]>,
    /// For the last two glyphs, whether each was text. A space counts only once text follows it.
    recent: [bool; 2],
    at: usize,
}

impl Splitter {
    /// Notes whether a glyph was text; true when a space came right before it.
    fn remember(&mut self, is_text: bool) -> bool {
        let next = (self.at + 1) % 2;
        let after_space = self.recent[self.at] && !self.recent[next];
        self.recent[self.at] = is_text;
        self.at = next;
        after_space
    }

    fn space_is_due(&self) -> bool {
        self.recent[self.at] && !self.recent[(self.at + 1) % 2]
    }

    fn forget(&mut self) {
        self.recent = [false; 2];
        self.at = 0;
    }

    fn flush(&mut self) {
        if let Some(mut item) = self.current.take() {
            item.text = normalize(&item.text);
            item.width = item.width.abs();
            self.items.push(item);
        }
    }

    /// A space that is an item of its own.
    fn push_space(&mut self, width: f64) {
        let font = self.items.last().map_or(0, |i| i.font);
        let transform = self.pen.unwrap_or_default();
        self.items.push(TextItem { text: " ".into(), transform, width: width.abs(), font, ..TextItem::default() });
    }

    fn end_line(&mut self) {
        self.forget();
        if let Some(item) = &mut self.current {
            item.ends_line = true;
            self.flush();
        } else {
            self.items.push(TextItem { ends_line: true, ..TextItem::default() });
        }
    }

    fn grow(&mut self, width: f64) {
        if let Some(item) = &mut self.current {
            item.width += width;
        }
    }

    /// PDF.js's `compareWithLastPosition`: what the way from the last glyph to this one means. False when
    /// this one is out of the visible page.
    fn advance_to(&mut self, g: &Glyph, view: &[f64; 4]) -> bool {
        let [x, y] = g.origin;
        if x + g.width < view[0] || x > view[2] || y < view[1] || y > view[3] {
            return false;
        }
        let Some(pen) = self.pen.filter(|pen| pen[4..] != g.origin) else { return true };
        let [across, up] = {
            let to = along_line(g.origin, &g.matrix);
            let from = along_line([pen[4], pen[5]], &[pen[0], pen[1], pen[2], pen[3]]);
            [to[0] - from[0], to[1] - from[1]]
        };
        let size = self.height;
        if across < size * BACKWARDS {
            if up.abs() > 0.5 * size {
                self.end_line();
            } else {
                self.forget();
                self.flush();
            }
            return true;
        }
        if up.abs() > size {
            self.end_line();
            return true;
        }
        if across <= size * NOT_A_SPACE {
            self.forget();
        }
        if across <= size * TRACKING {
            if self.space_is_due() {
                self.forget();
                self.flush();
                self.push_space(across);
            } else {
                self.grow(across);
            }
        } else {
            self.forget();
            match &mut self.current {
                Some(item) if (size * SPACE.start()..=size * SPACE.end()).contains(&across) => {
                    item.text.push(' ');
                    item.width += across;
                }
                _ => {
                    self.flush();
                    self.push_space(across);
                }
            }
        }
        if up.abs() > size * VERTICAL_SHIFT {
            self.flush();
        }
        true
    }

    fn draw(&mut self, g: &Glyph) {
        let [a, b, c, d] = g.matrix;
        let [x, y] = g.origin;
        let after_space = self.remember(true);
        let height = c.hypot(d);
        if self.current.is_none() {
            self.height = height;
        }
        let new = || TextItem { transform: [a, b, c, d, x, y], height, font: g.font, ..TextItem::default() };
        let item = self.current.get_or_insert_with(new);
        item.width += g.width;
        if after_space {
            item.text.push(' ');
        }
        item.text.push_str(&g.text);
        let along = a.hypot(b);
        self.pen = Some([a, b, c, d, x + g.width * a / along, y + g.width * b / along]);
    }
}

/// A point measured along the line of text, and across it.
fn along_line([x, y]: [f64; 2], [a, b, c, d]: &[f64; 4]) -> [f64; 2] {
    [(a * x + b * y) / a.hypot(*b), (c * x + d * y) / c.hypot(*d)]
}

/// Spells out the characters PDF.js does: ligatures, spaces of a fixed width, the signs µ and Ω.
fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{fb05}' => out.push_str("ſt"),
            '\u{a0}'
            | '\u{b5}'
            | '\u{37e}'
            | '\u{eb3}'
            | '\u{2000}'..='\u{200a}'
            | '\u{202f}'
            | '\u{2126}'
            | '\u{fb00}'..='\u{fb06}' => out.extend(c.nfkc()),
            _ => out.push(c),
        }
    }
    out
}
