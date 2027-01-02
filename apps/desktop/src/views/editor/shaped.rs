use super::*;
use crate::ui::assets::needs_system_font;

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

pub(super) struct Lead {
    pub(super) line: WrappedLine,
    pub(super) len: usize,
    pub(super) width: Pixels,
    pub(super) dy: Pixels,
}

pub(super) struct Shaped {
    pub(super) line: Option<WrappedLine>,
    pub(super) lead: Option<Lead>,
    pub(super) subs: Vec<(usize, usize, usize)>,
    pub(super) formula: Option<(String, bool)>,
    pub(super) picture: Option<md::Image>,
}

pub(super) type Drawing = Option<(Arc<Image>, Size<Pixels>)>;

pub(super) type Figures = FastMap<u64, (u64, Drawing)>;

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

pub(super) fn failed(kept: &Figures, key: u64) -> bool {
    kept.get(&key).is_some_and(|(_, drawing)| drawing.is_none())
}

pub struct RunStyle {
    pub heading: bool,
    pub soft: bool,
    pub italic: bool,
    pub mono: bool,
    pub tint: Option<Hsla>,
}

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
                    ..font(match (code, titled && !slanted && !upright) {
                        (true, _) => t.mono,
                        (_, true) => crate::ui::assets::TITLE,
                        _ => t.sans,
                    })
                },
                color,
                background_color: (f & md::CODE != 0).then_some(t.code_bg),
                underline,
                strikethrough: (f & md::STRIKE != 0)
                    .then_some(StrikethroughStyle { thickness: px(1.), color: Some(color) }),
            }
        };
        if (code || slanted) && text.get(i..j).is_some_and(|s| s.chars().any(needs_system_font)) {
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
