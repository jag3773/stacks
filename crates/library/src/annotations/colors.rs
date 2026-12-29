//! Colours by name, and the callout each one is written as.

use std::collections::BTreeMap;

use super::{Annotation, AnnotationKind};
use crate::js::{re, trim};

/// Where each colour ends on the wheel, in degrees. Readers use different shades of the same few
/// colours; the ranges put each shade on its name.
const HUES: [(f64, &str); 9] = [
    (15., "red"),
    (42., "orange"),
    (70., "yellow"),
    (165., "green"),
    (190., "cyan"),
    (248., "blue"),
    (285., "purple"),
    (345., "magenta"),
    (360., "red"),
];

pub const COLOR_NAMES: [&str; 9] = ["red", "orange", "yellow", "green", "cyan", "blue", "purple", "magenta", "gray"];

/// The name of a colour. One that is almost grey, black or white is "gray".
pub fn color_name(rgb: [u8; 3]) -> &'static str {
    let [r, g, b] = rgb.map(|v| f64::from(v) / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let light = (max + min) / 2.;
    let spread = max - min;
    let saturation = if spread == 0. { 0. } else { spread / (1. - (2. * light - 1.).abs()) };
    if saturation < 0.2 || !(0.08..=0.97).contains(&light) {
        return "gray";
    }
    let hue = if max == r {
        60. * (((g - b) / spread) % 6.)
    } else if max == g {
        60. * ((b - r) / spread + 2.)
    } else {
        60. * ((r - g) / spread + 4.)
    };
    let hue = if hue < 0. { hue + 360. } else { hue };
    HUES.iter().find(|(end, _)| hue < *end).map_or("red", |(_, name)| name)
}

/// How annotations of a colour are written: `> [!callout] Label`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorRule {
    pub callout: String,
    pub label: String,
}

impl ColorRule {
    fn new(callout: &str, label: &str) -> ColorRule {
        ColorRule { callout: callout.to_string(), label: label.to_string() }
    }
}

/// By name of colour, and "default" and "note".
pub type ColorMap = BTreeMap<String, ColorRule>;

/// The rules of a vault that sets none. The plugin writes the same.
pub const DEFAULT_COLOR_MAP: &str = "yellow: quote, Quote
red: important, Important
green: tip, Follow up
blue: example, Image
default: quote, Highlight
note: note, Note";

/// Reads the rules of the setting, one `colour: callout, Label` to a line. "default" is for the colours
/// without a rule, "note" for sticky notes and text boxes; `#rrggbb` stands for the colour of that name.
/// Also gives the lines that are not a rule, to show the user.
pub fn parse_color_map(text: &str) -> (ColorMap, Vec<String>) {
    let mut map = ColorMap::new();
    let mut errors = Vec::new();
    for line in text.split('\n').map(trim) {
        if line.is_empty() || line.starts_with('#') && !re!(r"(?i)^#[0-9a-f]{6}\s*:").is_match(line) {
            continue;
        }
        match parse_rule(line) {
            Some((color, rule)) => {
                map.insert(color, rule);
            }
            None => errors.push(line.to_string()),
        }
    }
    (map, errors)
}

fn parse_rule(line: &str) -> Option<(String, ColorRule)> {
    let m = re!(r"^([#\w-]+)\s*:\s*([\w-]+)\s*(?:,\s*(.+))?$").captures(line)?;
    let color = match m[1].to_ascii_lowercase().as_str() {
        "grey" => "gray".to_string(),
        name @ ("default" | "note") => name.to_string(),
        name if COLOR_NAMES.contains(&name) => name.to_string(),
        name => color_name(hex(name)?).to_string(),
    };
    let callout = m[2].to_ascii_lowercase();
    let label = m.get(3).map(|label| trim(label.as_str())).filter(|label| !label.is_empty());
    let label = label.map(str::to_string).unwrap_or_else(|| {
        let (first, rest) = callout.split_at(1); // ASCII, by the pattern
        first.to_ascii_uppercase() + rest
    });
    Some((color, ColorRule { callout, label }))
}

/// The colour written `#rrggbb`.
fn hex(s: &str) -> Option<[u8; 3]> {
    let digits = s.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub fn rule_for(a: &Annotation, map: &ColorMap) -> ColorRule {
    if a.kind == AnnotationKind::Note {
        return map.get("note").cloned().unwrap_or_else(|| ColorRule::new("note", "Note"));
    }
    let own = a.color.and_then(|color| map.get(color));
    own.or_else(|| map.get("default")).cloned().unwrap_or_else(|| ColorRule::new("quote", "Highlight"))
}
