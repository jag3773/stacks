use gpui::{BoxShadow, Hsla, Pixels, WindowAppearance, hsla, point, px, rgb};

use logic::lang::tr;
use logic::prefs::Prefs;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Page {
    Narrow,
    #[default]
    Normal,
    Wide,
    Full,
}

impl Page {
    pub const ALL: [Page; 4] = [Page::Narrow, Page::Normal, Page::Wide, Page::Full];

    pub fn key(self) -> &'static str {
        match self {
            Page::Narrow => "narrow",
            Page::Normal => "normal",
            Page::Wide => "wide",
            Page::Full => "full",
        }
    }

    pub fn of(key: &str) -> Self {
        Self::ALL.into_iter().find(|p| p.key() == key).unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Narrow => tr("Narrow", "Étroite"),
            Page::Normal => tr("Normal", "Normale"),
            Page::Wide => tr("Wide", "Large"),
            Page::Full => tr("Full width", "Pleine largeur"),
        }
    }

    pub fn measure(self, size: f32) -> Pixels {
        let base = match self {
            Page::Narrow => 560.,
            Page::Normal => 720.,
            Page::Wide => 960.,
            Page::Full => return px(f32::MAX),
        };
        px(base * size / 16.)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Wide {
    Column,
    #[default]
    Centered,
}

impl Wide {
    pub const ALL: [Wide; 2] = [Wide::Column, Wide::Centered];

    pub fn key(self) -> &'static str {
        match self {
            Wide::Column => "column",
            Wide::Centered => "center",
        }
    }

    pub fn of(key: &str) -> Self {
        Self::ALL.into_iter().find(|w| w.key() == key).unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Wide::Column => tr("In the text column", "Dans la colonne du texte"),
            Wide::Centered => tr("Centered, wider than the text", "Centrés, plus larges que le texte"),
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: Hsla,
    pub text: Hsla,
    pub dim: Hsla,
    pub soft: Hsla,
    pub accent: Hsla,
    pub signal: Hsla,
    pub selection: Hsla,
    pub code_bg: Hsla,
    pub panel: Hsla,
    pub border: Hsla,
    pub ground: Hsla,
    pub string: Hsla,
    pub number: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub size: f32,
    pub ui: f32,
    pub page: Page,
    pub wide: Wide,
    pub bar: bool,
    pub motion: bool,
    pub sans: &'static str,
    pub mono: &'static str,
}

const SIGNAL: u32 = 0xff5a1f;

pub const THEMES: &[(&str, [u32; 7])] = &[
    ("Stacks Dark", [0x12171d, 0xe3e8ee, 0x6b7685, 0xff8a5c, 0x1b2129, 0x171d24, 0x252d37]),
    ("Stacks Light", [0xffffff, 0x0f1419, 0x9aa3af, 0xb93a0b, 0xeef1f4, 0xfafbfc, 0xdadfe6]),
    ("Dracula", [0x282a36, 0xf8f8f2, 0x6272a4, 0xbd93f9, 0x21222c, 0x343746, 0x44475a]),
    ("One Dark", [0x282c34, 0xabb2bf, 0x5c6370, 0x61afef, 0x21252b, 0x2c313a, 0x3e4451]),
    ("Gruvbox Dark", [0x282828, 0xebdbb2, 0x928374, 0xfabd2f, 0x32302f, 0x3c3836, 0x504945]),
    ("Nord", [0x2e3440, 0xd8dee9, 0x616e88, 0x88c0d0, 0x3b4252, 0x3b4252, 0x4c566a]),
    ("Catppuccin Mocha", [0x1e1e2e, 0xcdd6f4, 0x6c7086, 0xcba6f7, 0x181825, 0x313244, 0x45475a]),
    ("Tokyo Night", [0x1a1b26, 0xc0caf5, 0x565f89, 0x7aa2f7, 0x16161e, 0x24283b, 0x3b4261]),
    ("Rosé Pine", [0x191724, 0xe0def4, 0x6e6a86, 0xebbcba, 0x1f1d2e, 0x26233a, 0x403d52]),
    ("Solarized Dark", [0x002b36, 0x93a1a1, 0x586e75, 0x268bd2, 0x073642, 0x073642, 0x0a4856]),
    ("Solarized Light", [0xfdf6e3, 0x586e75, 0x93a1a1, 0x268bd2, 0xeee8d5, 0xfffbf0, 0xd9d2c2]),
    ("Catppuccin Latte", [0xeff1f5, 0x4c4f69, 0x9ca0b0, 0x8839ef, 0xe6e9ef, 0xffffff, 0xccd0da]),
    ("Gruvbox Light", [0xfbf1c7, 0x3c3836, 0x928374, 0xb57614, 0xf2e5bc, 0xf9f5d7, 0xd5c4a1]),
];

impl Theme {
    pub fn of(prefs: &Prefs, appearance: WindowAppearance) -> Self {
        let dark = matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let system = &THEMES[if dark { 0 } else { 1 }];
        let (name, colors) = THEMES.iter().find(|t| t.0 == prefs.theme).unwrap_or(system);
        let [bg, text, dim, accent, code_bg, panel, border] = colors.map(|c| Hsla::from(rgb(c)));
        let ground = match *name {
            "Stacks Light" => rgb(0xf4f5f7).into(),
            "Stacks Dark" => rgb(0x0a0d11).into(),
            _ => ground_of(bg),
        };
        let (sans, mono) = crate::ui::assets::chosen_fonts(prefs);
        let share = (0..=15)
            .map(|i| if bg.l < 0.5 { 0.25 } else { 0.2 } - i as f32 * 0.01)
            .find(|&a| [bg, panel].iter().all(|b| contrast(text, blend(accent, *b, a)) >= 4.5))
            .unwrap_or(0.12);
        let picked = [bg, panel, blend(accent, bg, share), blend(accent, panel, share)];
        let text = picked.iter().chain([&code_bg, &ground]).fold(text, |c, b| legible(c, *b));
        let soft = (0..=20)
            .map(|i| blend(text, bg, 0.5 + i as f32 * 0.025))
            .find(|c| [bg, panel, code_bg, ground].iter().all(|b| contrast(*c, *b) >= 4.5))
            .unwrap_or(text);
        let accent_read = (0..4).fold(accent, |a, _| {
            let pills = [blend(a, bg, 0.1), blend(a, ground, 0.1)];
            picked.iter().chain([&ground]).chain(&pills).fold(a, |c, b| legible(c, *b))
        });
        let code = |by: f32| {
            [bg, code_bg].iter().fold(Hsla { h: (accent_read.h + by).fract(), ..accent_read }, |c, b| legible(c, *b))
        };
        Self {
            bg,
            text,
            dim,
            soft,
            accent: accent_read,
            signal: if name.starts_with("Stacks") { rgb(SIGNAL).into() } else { accent },
            string: code(0.33),
            number: code(0.6),
            line: reach(reach(dim, bg, 3.), code_bg, 3.),
            selection: accent.opacity(share),
            hover: text.opacity(0.07),
            pressed: text.opacity(0.13),
            code_bg,
            panel,
            border,
            ground,
            size: prefs.size,
            ui: (prefs.size / 16.).clamp(0.85, 1.5),
            page: Page::of(&prefs.page),
            wide: Wide::of(&prefs.wide),
            bar: prefs.bar != "off",
            motion: prefs.motion != "off",
            sans,
            mono,
        }
    }
}

impl Theme {
    pub fn px(&self, v: f32) -> Pixels {
        px(v * self.ui)
    }

    pub fn font_small(&self) -> Pixels {
        self.px(12.)
    }

    pub fn font_body(&self) -> Pixels {
        self.px(13.)
    }

    pub fn small(&self) -> Pixels {
        self.px(6.)
    }

    pub fn tab(&self) -> Pixels {
        self.px(9.)
    }

    pub fn large(&self) -> Pixels {
        self.px(8.)
    }

    pub fn sheet(&self) -> Pixels {
        self.px(12.)
    }

    pub fn band(&self) -> Pixels {
        self.px(10.)
    }

    pub fn selection_idle(&self) -> Hsla {
        self.selection.opacity(0.5)
    }

    pub fn drop_tint(&self) -> Hsla {
        self.accent.opacity(0.12)
    }

    pub fn pill_tint(&self) -> Hsla {
        self.accent.opacity(0.1)
    }

    pub fn lifted(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: hsla(0., 0., 0., 0.18),
            offset: point(px(0.), self.px(1.)),
            blur_radius: self.px(6.),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    pub fn floating(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: hsla(0., 0., 0., 0.28),
            offset: point(px(0.), self.px(6.)),
            blur_radius: self.px(20.),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    pub fn highlight(&self, i: usize) -> Hsla {
        let tint = highlight_tint(i);
        (0..=30)
            .map(|k| blend(tint, self.bg, 0.4 - k as f32 * 0.01))
            .find(|c| contrast(self.text, *c) >= 4.5)
            .unwrap_or(self.bg)
    }

    pub fn hue(&self, h: f32, under: Hsla) -> Hsla {
        legible(Hsla { h, s: 0.7, l: 0.5, a: 1. }, under)
    }

    pub fn danger_hover(&self) -> Hsla {
        Hsla { a: 0.2, ..Hsla { h: RED, s: 0.7, l: 0.5, a: 1. } }
    }

    pub fn callout_label(&self, tint: Hsla) -> Hsla {
        blend(legible(tint, blend(tint, self.bg, 0.1)), self.text, 0.1)
    }
}

fn ground_of(bg: Hsla) -> Hsla {
    let lower = |by: f32| Hsla { l: bg.l * (1. - by), s: bg.s.min(0.3), ..bg };
    (0..25).map(|i| lower(0.075 + i as f32 * 0.02)).find(|g| contrast(*g, bg) >= 1.08).unwrap_or(hsla(0., 0., 0., 1.))
}

pub fn frame_radius() -> Pixels {
    px(12.)
}

pub fn frame_shadow(blur: Pixels) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla(0., 0., 0., 0.35),
        offset: point(px(0.), px(2.)),
        blur_radius: blur,
        spread_radius: px(0.),
        inset: false,
    }]
}

pub fn highlight_tint(i: usize) -> Hsla {
    Hsla { h: HIGHLIGHTS[i.min(HIGHLIGHTS.len() - 1)], s: 0.9, l: 0.55, a: 1. }
}

const HIGHLIGHTS: [f32; 5] = [0.14, 0.36, 0.58, 0.93, 0.76];

#[cfg(test)]
const HUES: [f32; 5] = [GREEN, PURPLE, ORANGE, RED, BLUE];
pub const GREEN: f32 = 0.38;
pub const RED: f32 = 0.;
const PURPLE: f32 = 0.75;
const ORANGE: f32 = 0.09;
const BLUE: f32 = 0.58;

pub fn callout_hue(label: &str) -> f32 {
    match label.to_ascii_lowercase().as_str() {
        "[!tip]" | "[!success]" => GREEN,
        "[!important]" => PURPLE,
        "[!warning]" => ORANGE,
        "[!caution]" | "[!danger]" | "[!error]" => RED,
        _ => BLUE,
    }
}

pub fn rgb8(c: Hsla) -> [u8; 3] {
    let c = c.to_rgb();
    [c.r, c.g, c.b].map(|v| (v * 255.).round() as u8)
}

pub fn hex(c: Hsla) -> String {
    let [r, g, b] = rgb8(c);
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn look(t: &Theme) -> platform::figure::Look {
    platform::figure::Look {
        dark: t.bg.l < 0.5,
        bg: hex(t.bg),
        fill: hex(t.code_bg),
        text: hex(t.text),
        line: hex(t.line),
        font: t.sans.to_string(),
        fonts: (t.sans, t.mono),
    }
}

fn luminance(color: Hsla) -> f32 {
    let c = color.to_rgb();
    let linear = |x: f32| if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn legible(color: Hsla, bg: Hsla) -> Hsla {
    reach(color, bg, 4.5)
}

pub fn reach(color: Hsla, bg: Hsla, ratio: f32) -> Hsla {
    let step = if luminance(bg) > 0.18 { -0.02 } else { 0.02 };
    let mut color = color;
    while contrast(color, bg) < ratio && (0.0..=1.0).contains(&(color.l + step)) {
        color.l += step;
    }
    color
}

pub fn blend(top: Hsla, under: Hsla, share: f32) -> Hsla {
    let (a, b) = (top.to_rgb(), under.to_rgb());
    let mix = |x: f32, y: f32| x * share + y * (1. - share);
    Hsla::from(gpui::Rgba { r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: 1. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::WindowAppearance;

    #[test]
    fn fonts_are_part_of_the_theme() {
        let theme = Theme::of(&Prefs::parse("theme=Stacks Light\n"), WindowAppearance::Light);
        assert_eq!((theme.sans, theme.mono), crate::ui::assets::APP_FONTS);
        assert!(theme != Theme { sans: "Other", ..theme } && theme != Theme { mono: "Other", ..theme });
    }

    #[test]
    fn every_theme_reads() {
        for (name, _) in THEMES {
            let t = Theme::of(&Prefs::parse(&format!("theme={name}\n")), WindowAppearance::Light);
            assert!(contrast(t.bg, t.panel) >= 1.03, "{name}: bg and panel too close to tell the zones apart");
            assert!(contrast(t.soft, t.bg) >= 4.5 && contrast(t.soft, t.panel) >= 4.5, "{name}: soft");
            assert!(
                contrast(t.ground, t.bg) >= 1.08,
                "{name}: ground and sheet too close ({:.3})",
                contrast(t.ground, t.bg)
            );
            for (what, fg) in [("text", t.text), ("soft", t.soft), ("accent", t.accent)] {
                assert!(contrast(fg, t.ground) >= 4.5, "{name}: {what} on the ground {:.2}", contrast(fg, t.ground));
            }
            assert!(contrast(t.accent, t.bg) >= 4.5, "{name}: accent");
            for h in HUES {
                let tint = Hsla { h, s: 0.7, l: 0.5, a: 1. };
                let under = blend(tint, t.bg, 0.1);
                assert!(contrast(legible(tint, under), under) >= 4.5, "{name}: panel {h}");
                let label = contrast(t.callout_label(tint), under);
                assert!(
                    label >= 4.5 && label <= contrast(t.text, under).max(4.5) + 1.,
                    "{name}: callout label {h} {label:.2}"
                );
            }
        }
    }

    #[test]
    fn board_columns_stand_out() {
        let mut fails = Vec::new();
        for (name, _) in THEMES {
            for look in [WindowAppearance::Light, WindowAppearance::Dark] {
                let t = Theme::of(&Prefs::parse(&format!("theme={name}\n")), look);
                let (page, mark) = (contrast(t.code_bg, t.bg), contrast(t.bg, t.accent));
                if page < 1.05 || mark < 2.5 {
                    fails.push(format!("{name}: column on page {page:.2}, check mark on accent {mark:.2}"));
                }
            }
        }
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }

    fn over(color: Hsla, under: Hsla) -> Hsla {
        blend(Hsla { a: 1., ..color }, under, color.a)
    }

    #[test]
    fn every_pair_reads() {
        let mut fails = Vec::new();
        for (name, _) in THEMES {
            let t = Theme::of(&Prefs::parse(&format!("theme={name}\n")), WindowAppearance::Light);
            let (picked, picked_panel) = (over(t.selection, t.bg), over(t.selection, t.panel));
            let mut pairs = vec![
                ("soft/bg", t.soft, t.bg, 4.5),
                ("soft/panel", t.soft, t.panel, 4.5),
                ("soft/code", t.soft, t.code_bg, 4.5),
                ("text/selection", t.text, picked, 4.5),
                ("text/selection panel", t.text, picked_panel, 4.5),
                ("text/key cap", t.text, over(t.panel.opacity(0.7), picked_panel), 4.5),
                ("accent/bg", t.accent, t.bg, 4.5),
                ("accent/panel", t.accent, t.panel, 4.5),
                ("accent/selection", t.accent, picked, 4.5),
                ("accent/selection panel", t.accent, picked_panel, 4.5),
                ("text/selection half", t.text, over(t.selection_idle(), t.panel), 4.5),
                ("accent/selection half", t.accent, over(t.selection_idle(), t.panel), 4.5),
                ("text/ground", t.text, t.ground, 4.5),
                ("accent/ground", t.accent, t.ground, 4.5),
                ("accent/pill", t.accent, over(t.pill_tint(), t.bg), 4.5),
                ("bg/accent", t.bg, t.accent, 4.5),
                ("accent/pill ground", t.accent, over(t.pill_tint(), t.ground), 4.5),
                ("string/bg", t.string, t.bg, 4.5),
                ("string/code", t.string, t.code_bg, 4.5),
                ("number/bg", t.number, t.bg, 4.5),
                ("number/code", t.number, t.code_bg, 4.5),
                ("line/bg", t.line, t.bg, 3.),
                ("line/code", t.line, t.code_bg, 3.),
            ];
            for i in 0..HIGHLIGHTS.len() {
                pairs.push(("text/highlight", t.text, t.highlight(i), 4.5));
            }
            for h in HUES {
                pairs.push(("hue/panel", t.hue(h, t.panel), t.panel, 4.5));
            }
            for c in logic::diagram::COLORS {
                pairs.push(("diagram/bg", legible(rgb(c).into(), t.bg), t.bg, 4.5));
            }
            for (what, fg, bg, min) in pairs {
                let got = contrast(fg, bg);
                if got < min {
                    fails.push(format!("{name}: {what} {got:.2}"));
                }
            }
        }
        assert!(fails.is_empty(), "{} pairs under the bar:\n{}", fails.len(), fails.join("\n"));
    }

    #[test]
    fn hover_and_pressed_show() {
        let mut fails = Vec::new();
        for (name, _) in THEMES {
            let t = Theme::of(&Prefs::parse(&format!("theme={name}\n")), WindowAppearance::Light);
            let picked = over(t.selection, t.panel);
            for (what, under) in [("bg", t.bg), ("panel", t.panel), ("code", t.code_bg), ("selection", picked)] {
                let (hover, pressed) = (over(t.hover, under), over(t.pressed, under));
                if contrast(hover, under) < 1.05 || contrast(pressed, hover) < 1.03 {
                    fails.push(format!("{name}: hover or pressed invisible on {what}"));
                }
                if hover == t.border || pressed == t.border {
                    fails.push(format!("{name}: hover is the colour of a line on {what}"));
                }
            }
        }
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }

    #[test]
    fn the_open_row_differs_from_the_selection() {
        let mut fails = Vec::new();
        for (name, _) in THEMES {
            let t = Theme::of(&Prefs::parse(&format!("theme={name}\n")), WindowAppearance::Light);
            let (open, picked) = (over(t.pill_tint(), t.bg), over(t.selection, t.bg));
            if contrast(open, t.bg) < 1.03 {
                fails.push(format!("{name}: the open row does not show on the sheet ({:.3})", contrast(open, t.bg)));
            }
            if contrast(picked, open) < 1.02 {
                fails.push(format!(
                    "{name}: the selection is not told from the open row ({:.3})",
                    contrast(picked, open)
                ));
            }
        }
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }

    #[test]
    fn commented_passages_differ_from_the_selection() {
        let mut fails = Vec::new();
        for (name, _) in THEMES {
            let t = Theme::of(&Prefs::parse(&format!("theme={name}\n")), WindowAppearance::Light);
            let tint = |on| over(crate::ui::widgets::passage_tint(t, on), t.bg);
            let (quiet, active, picked) = (tint(false), tint(true), over(t.selection, t.bg));
            let ratios = [
                ("quiet/sheet", contrast(quiet, t.bg), 1.03),
                ("active/quiet", contrast(active, quiet), 1.03),
                ("active/selection", contrast(active, picked), 1.02),
            ];
            for (what, got, least) in ratios {
                if got < least {
                    fails.push(format!("{name}: {what} {got:.3} < {least}"));
                }
            }
            for (what, color) in [("text", t.text), ("accent", t.accent)] {
                if contrast(color, active) < 4.5 {
                    fails.push(format!(
                        "{name}: {what} does not read on the active passage ({:.2})",
                        contrast(color, active)
                    ));
                }
            }
        }
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }

    #[test]
    fn the_ground_shows_the_sheet_and_carries_text() {
        let mut fails = Vec::new();
        for (name, _) in THEMES {
            let t = Theme::of(&Prefs::parse(&format!("theme={name}\n")), WindowAppearance::Light);
            let line = format!("{name}: ground {} sheet {}", hex(t.ground), hex(t.bg));
            if contrast(t.ground, t.bg) < 1.03 {
                fails.push(format!("{line}: the sheet does not show on the ground ({:.3})", contrast(t.ground, t.bg)));
            }
            for (what, fg) in [("text", t.text), ("soft", t.soft), ("accent", t.accent)] {
                if contrast(fg, t.ground) < 4.5 {
                    fails.push(format!("{line}: {what} {:.2} on the ground", contrast(fg, t.ground)));
                }
            }
        }
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }

    #[test]
    fn hex_rounds_to_the_nearest_channel_on_edge_values() {
        let h = |h, s, l| hex(Hsla { h, s, l, a: 1. });
        assert_eq!(h(0., 0., 0.), "#000000");
        assert_eq!(h(0., 0., 1.), "#ffffff");
        assert_eq!(h(0.7, 0., 0.5), "#808080");
        assert_eq!(h(0., 1., 0.5), "#ff0000");
        assert_eq!(h(1., 1., 0.5), "#ff0000");
        assert_eq!(h(1. / 3., 1., 0.5), "#00ff00");
        assert_eq!(h(2. / 3., 1., 0.5), "#0000ff");
        assert_eq!(h(0., 1., 0.25), "#800000");
        assert_eq!(rgb8(Hsla { h: 0.3, s: 0.4, l: 0.5, a: 0.2 }), rgb8(Hsla { h: 0.3, s: 0.4, l: 0.5, a: 1. }));
    }

    #[test]
    fn every_callout_type_has_a_hue_of_the_recipe() {
        for label in [
            "[!note]",
            "[!TIP]",
            "[!success]",
            "[!important]",
            "[!warning]",
            "[!caution]",
            "[!danger]",
            "[!error]",
            "[!unknown]",
        ] {
            assert!(HUES.contains(&callout_hue(label)), "{label}");
        }
    }

    #[test]
    fn page_width_follows_the_text_size() {
        assert_eq!(Page::Normal.measure(16.), px(720.));
        assert_eq!(Page::Normal.measure(32.), px(1440.));
        assert!(
            Page::Narrow.measure(16.) < Page::Normal.measure(16.)
                && Page::Normal.measure(16.) < Page::Wide.measure(16.)
        );
        assert!(Page::Wide.measure(16.) < Page::Full.measure(16.));
        assert!(
            Page::ALL.into_iter().all(|p| Page::of(p.key()) == p)
                && Wide::ALL.into_iter().all(|w| Wide::of(w.key()) == w)
        );
        assert_eq!(
            (Page::of(""), Page::of("?"), Wide::of(""), Wide::of("?")),
            (Page::Normal, Page::Normal, Wide::Centered, Wide::Centered)
        );
    }
}
