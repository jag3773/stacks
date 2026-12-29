//! The glyphs of a page, in the order they are drawn, rebuilt from PDFium's characters.

use std::collections::HashMap;

use crate::{
    FontWidths,
    handles::{Char, Page, TextPage},
};

/// One drawn glyph.
#[derive(Clone, Debug)]
pub struct Glyph {
    /// What it stands for: several characters for a ligature.
    pub text: String,
    pub origin: [f64; 2],
    /// The text matrix times the font size: `[a, b, c, d]`.
    pub matrix: [f64; 4],
    /// How far it moves the pen, on the page.
    pub width: f64,
    /// The same, in thousandths of the font size.
    pub units: f64,
    pub font: usize,
    pub size: f64,
}

const LIGATURES: [(&str, char); 6] = [("ff", 'ﬀ'), ("fi", 'ﬁ'), ("fl", 'ﬂ'), ("ffi", 'ﬃ'), ("ffl", 'ﬄ'), ("st", 'ﬆ')];

pub fn read(page: &Page) -> Vec<Glyph> {
    let Some(text) = page.text() else { return Vec::new() };
    // PDFium may put the pieces of a line in another order than they are drawn in.
    let order: HashMap<usize, usize> = page.drawing_order().into_iter().enumerate().map(|(n, o)| (o, n)).collect();
    let mut glyphs: Vec<(usize, Glyph)> = Vec::new();
    for char in text.chars() {
        let place = order.get(&char.object).copied().unwrap_or(usize::MAX);
        // PDFium gives a hyphen at the end of a line as U+0002.
        let c = if char.code == 2 { '-' } else { char::from_u32(char.code).unwrap_or(char::REPLACEMENT_CHARACTER) };
        // It also cuts a ligature into characters that share one origin.
        if let Some((_, g)) = glyphs.last_mut().filter(|(p, g)| *p == place && g.origin == char.origin && c != ' ') {
            g.text.push(c);
            let ligature = LIGATURES.iter().find(|(letters, _)| *letters == g.text).map(|(_, l)| *l as u32);
            (g.width, g.units) = width(&text, &char, ligature);
            continue;
        }
        let (width, units) = width(&text, &char, Some(c as u32));
        let matrix = char.matrix.map(|v| v * char.size);
        let Char { origin, font, size, .. } = char;
        glyphs.push((place, Glyph { text: c.to_string(), origin, matrix, width, units, font, size }));
    }
    glyphs.sort_by_key(|(place, _)| *place);
    glyphs.into_iter().map(|(_, g)| g).collect()
}

/// How wide a glyph is, on the page and in thousandths of the font size. Neither source is right alone:
/// the font knows nothing, or gives a default, when `code` does not lead back to the glyph; the box can
/// only be too wide. So the smaller of the two.
fn width(text: &TextPage, char: &Char, code: Option<u32>) -> (f64, f64) {
    let [a, b, ..] = char.matrix;
    let along = a.hypot(b) * char.size;
    let boxed = if b == 0. { char.loose_box[0] } else { char.loose_box[1] };
    let boxed_units = if along > 0. { boxed / along * 1000. } else { 0. };
    let units = code.map_or(0., |code| text.advance(char, code));
    if units > 0. && (units < boxed_units || boxed_units <= 0.) {
        (units / 1000. * along, units)
    } else {
        (boxed, boxed_units)
    }
}

/// The width of each character, by font. A ligature has no character of its own to be looked up by.
pub fn widths(glyphs: &[Glyph]) -> FontWidths {
    let mut out = FontWidths::new();
    for g in glyphs {
        let mut chars = g.text.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            out.entry(g.font).or_default().insert(c, g.units);
        }
    }
    out
}
