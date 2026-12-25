//! What a line shows once shaped, kept from one layout to the next: its runs of text, its figure.

use super::*;
use crate::ui::assets::needs_system_font;

/// Fast hash (FxHash, mixed at the end): every line of the note is hashed on every
/// frame, and SipHash, the standard library's, spent a third of the time there. The
/// keys only come from the note: no need to resist whoever would choose them.
#[derive(Default)]
pub struct Fast(u64);

impl Fast {
    pub(super) fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for Fast {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        let mut last = [0u8; 8];
        last[..rest.len()].copy_from_slice(rest);
        self.add(u64::from_le_bytes(last) ^ (rest.len() as u64) << 56);
    }

    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }

    fn write_usize(&mut self, n: usize) {
        self.add(n as u64);
    }

    fn finish(&self) -> u64 {
        let mut h = self.0;
        h ^= h >> 33;
        h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
        h ^ (h >> 33)
    }
}

/// The styling of the line with hash `id`, reused from the kept ones, or made by `make`.
pub(super) fn cached_shape(
    map: &mut FastMap<u64, (Rc<Shaped>, u32)>,
    id: u64,
    frame: u32,
    make: impl FnOnce() -> Rc<Shaped>,
) -> Rc<Shaped> {
    if let Some((shape, used)) = map.get_mut(&id) {
        *used = frame;
        return shape.clone();
    }
    let shape = make();
    map.insert(id, (shape.clone(), frame));
    shape
}

pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<Fast>>;

/// The marker of a heading, drawn before its title.
pub(super) struct Lead {
    pub(super) line: WrappedLine,
    /// Bytes of the line it covers, and the room it takes (the title starts after it).
    pub(super) len: usize,
    pub(super) width: Pixels,
    /// How far down it is drawn so that its baseline is the title's.
    pub(super) dy: Pixels,
}

/// What a line displays, as long as neither it nor its context change.
pub(super) struct Shaped {
    pub(super) line: Option<WrappedLine>,
    /// A heading's `#` marker: shaped on its own at the body size, since a line has a single font size.
    pub(super) lead: Option<Lead>,
    /// Signs displayed in place of their ASCII spelling: (start byte,
    /// length in the text, displayed length).
    pub(super) subs: Vec<(usize, usize, usize)>,
    /// Formula on the line: its source, and whether it is display (block) math.
    pub(super) formula: Option<(String, bool)>,
    /// The picture the line points to.
    pub(super) picture: Option<md::Image>,
}

/// Figure ready to draw (`None`: invalid source) and its size.
pub(super) type Drawing = Option<(Arc<Image>, Size<Pixels>)>;

/// Drawn figures, by key; each with the key of its source alone (without the theme),
/// to show the old version while the new one is drawn.
pub(super) type Figures = FastMap<u64, (u64, Drawing)>;

/// The figure with key `key`, reused from the previous frame or drawn by `make`; if `lazy`,
/// only reused. As long as `make` has nothing (drawing in a background task), the previous version
/// of the same source (`family`), if there is one.
pub(super) fn cached(
    old: &mut Figures,
    kept: &mut Figures,
    (key, family): (u64, u64),
    lazy: bool,
    make: impl FnOnce() -> Option<Drawing>,
) -> Drawing {
    if let Some(entry) = old.remove(&key).or_else(|| kept.get(&key).cloned()) {
        kept.insert(key, entry.clone());
        return entry.1;
    }
    if lazy {
        return None;
    }
    if let Some(drawing) = make() {
        kept.insert(key, (family, drawing.clone()));
        return drawing;
    }
    let stale = *old.iter().find(|(_, (f, d))| *f == family && d.is_some())?.0;
    let entry = old.remove(&stale)?;
    kept.insert(stale, entry.clone());
    entry.1
}

/// The figure with this key was drawn, and it is invalid (not one that is still being drawn, which has no entry).
pub(super) fn failed(kept: &Figures, key: u64) -> bool {
    kept.get(&key).is_some_and(|(_, drawing)| drawing.is_none())
}

/// What, in a line's style, comes from its nature rather than its text.
pub struct RunStyle {
    pub heading: bool,
    /// The text is `soft` (a level 6 heading).
    pub soft: bool,
    pub italic: bool,
    pub mono: bool,
    /// Color of the callout the line is part of.
    pub tint: Option<Hsla>,
}

/// The styles of the line `text`, `flags` (one flag word per byte), in one piece
/// as long as nothing changes; `marked`: the byte is in the text being composed.
pub fn text_runs(
    t: &Theme,
    text: &str,
    flags: &[u16],
    marked: impl Fn(usize) -> bool,
    style: &RunStyle,
) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        let (f, m) = (flags[i], marked(i));
        let mut j = i + 1;
        while j < flags.len() && flags[j] == f && marked(j) == m {
            j += 1;
        }
        let color = if f & md::QUIET != 0 {
            t.soft
        } else if f & md::DIM != 0 {
            t.dim
        } else if f & md::STRING != 0 {
            t.string
        } else if f & md::NUMBER != 0 {
            t.number
        } else if f & md::MARK != 0
            && let Some(tint) = style.tint
        {
            t.callout_label(tint)
        } else if f & (md::LINK | md::TAG | md::MARK | md::KEYWORD) != 0 {
            t.accent
        } else if style.soft {
            t.soft
        } else {
            t.text
        };
        let (code, slanted) = (style.mono || f & md::CODE != 0, f & md::ITALIC != 0 || style.italic);
        let underline = (m || f & (md::LINK | md::UNDER) != 0).then_some(UnderlineStyle {
            thickness: px(1.),
            color: Some(if f & md::LINK != 0 { t.accent } else { color }.opacity(if f & md::UNDER != 0 {
                1.
            } else {
                0.5
            })),
            wavy: false,
        });
        let titled = style.heading && t.sans == crate::ui::assets::APP_FONTS.0;
        // `upright`: the characters the app's fonts lack, in the sans, not italic.
        let run = |len: usize, upright: bool| {
            let (code, slanted) = (code && !upright, slanted && !upright);
            TextRun {
                len,
                font: Font {
                    weight: if titled {
                        FontWeight::BOLD
                    } else if style.heading {
                        FontWeight::SEMIBOLD
                    } else if f & md::BOLD != 0 {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    },
                    style: if slanted { FontStyle::Italic } else { FontStyle::Normal },
                    // Titles are in the title font, or in the font chosen in the settings (code spans stay
                    // mono; the title font has no italic).
                    ..font(match (code, titled && !slanted && !upright) {
                        (true, _) => t.mono,
                        (_, true) => crate::ui::assets::TITLE,
                        _ => t.sans,
                    })
                },
                color,
                background_color: (f & md::CODE != 0).then_some(t.code_bg),
                // A single underline for the whole link, brackets included: gpui 0.2 leaves
                // a bit of underline in the margin if the underline changes style
                // right at a wrap.
                underline,
                strikethrough: (f & md::STRIKE != 0)
                    .then_some(StrikethroughStyle { thickness: px(1.), color: Some(color) }),
            }
        };
        if (code || slanted) && text.get(i..j).is_some_and(|s| s.chars().any(needs_system_font)) {
            // Cut into pieces of the same kind: with or without such characters.
            let mut piece = (i, needs_system_font(text[i..].chars().next().unwrap_or(' ')));
            for (k, c) in text[i..j].char_indices() {
                let (k, upright) = (i + k, needs_system_font(c));
                if upright != piece.1 {
                    runs.push(run(k - piece.0, piece.1));
                    piece = (k, upright);
                }
            }
            runs.push(run(j - piece.0, piece.1));
        } else {
            runs.push(run(j - i, false));
        }
        i = j;
    }
    runs
}
