//! The fonts that ship inside the binary: the window, the SVG figures and the PDF export all draw with them.

/// The fonts (text, code) drawn with: from the theme, or `APP_FONTS` where there is no theme.
pub type Fonts = (&'static str, &'static str);

/// The app's own fonts.
pub const APP_FONTS: Fonts = ("Inter", "JetBrains Mono NL");

/// Inter, JetBrains Mono without its ligatures, and Space Grotesk (SIL OFL licence, `fonts/`): the app
/// has its fonts without installing anything. Static fonts, because gpui 0.2 does not
/// bold a variable font.
pub const FONT_FILES: [&[u8]; 9] = [
    include_bytes!("../fonts/Inter-Regular.ttf"),
    include_bytes!("../fonts/Inter-Italic.ttf"),
    include_bytes!("../fonts/Inter-Bold.ttf"),
    include_bytes!("../fonts/Inter-BoldItalic.ttf"),
    include_bytes!("../fonts/JetBrainsMonoNL-Regular.ttf"),
    include_bytes!("../fonts/JetBrainsMonoNL-Italic.ttf"),
    include_bytes!("../fonts/JetBrainsMonoNL-Bold.ttf"),
    include_bytes!("../fonts/JetBrainsMonoNL-BoldItalic.ttf"),
    include_bytes!("../fonts/SpaceGrotesk-Bold.ttf"),
];

/// Where each family starts in `FONT_FILES`: regular, italic, bold, bold italic (titles have one face). A
/// face is found by `START + italic + 2 * bold`, never by a bare number.
pub const SANS_AT: usize = 0;
pub const MONO_AT: usize = 4;
pub const TITLE_AT: usize = 8;

/// Space Grotesk, bundled in Bold only: for titles (note headings, panel and board titles), never body
/// text. A view asks for it with `font(TITLE)` and `FontWeight::BOLD`. It has no italic.
pub const TITLE: &str = "Space Grotesk";

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bundled file parses, and each family starts where `SANS_AT`, `MONO_AT` and `TITLE_AT` say.
    #[test]
    fn bundled_fonts_parse_where_expected() {
        for (i, data) in FONT_FILES.iter().enumerate() {
            let face = ttf_parser::Face::parse(data, 0).unwrap_or_else(|e| panic!("font {i}: {e}"));
            let name = face.names().into_iter().filter(|n| n.name_id == 1).find_map(|n| n.to_string()).unwrap();
            let family = match i {
                SANS_AT..MONO_AT => "Inter",
                MONO_AT..TITLE_AT => "JetBrains Mono NL",
                _ => TITLE,
            };
            assert!(name.starts_with(family), "font {i}: {name}");
        }
    }
}
