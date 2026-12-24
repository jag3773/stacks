//! The fonts that ship inside the binary: the window, the SVG figures and the PDF export all draw with them.

/// The fonts (text, code) drawn with: from the theme, or `APP_FONTS` where there is no theme.
pub type Fonts = (&'static str, &'static str);

/// The app's own fonts.
pub const APP_FONTS: Fonts = ("IBM Plex Sans", "IBM Plex Mono");

/// IBM Plex Sans and Plex Mono (SIL OFL license, `assets/fonts/`), in the binary: the app
/// has its fonts without installing anything. Static fonts, because gpui 0.2 does not
/// bold a variable font.
pub const FONT_FILES: [&[u8]; 10] = [
    include_bytes!("../fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexSans-Italic.ttf"),
    include_bytes!("../fonts/IBMPlexSans-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexSans-BoldItalic.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Italic.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexMono-BoldItalic.ttf"),
    include_bytes!("../fonts/IBMPlexSerif-SemiBold.ttf"),
    include_bytes!("../fonts/IBMPlexSerif-SemiBoldItalic.ttf"),
];

/// Where each family starts in `FONT_FILES`: regular, italic, bold, bold italic (the serif: semibold and
/// its italic). A face is found by `START + italic + 2 * bold`, never by a bare number.
pub const SANS_AT: usize = 0;
pub const MONO_AT: usize = 4;
pub const SERIF_AT: usize = 8;

/// IBM Plex Serif, bundled in SemiBold (600) and its italic only: for titles (note headings, panel and
/// board titles), never body text. A view asks for it with `font(SERIF)` and `FontWeight::SEMIBOLD`.
pub const SERIF: &str = "IBM Plex Serif";

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bundled file parses, and each family starts where `SANS_AT`, `MONO_AT` and `SERIF_AT` say.
    #[test]
    fn bundled_fonts_parse_where_expected() {
        for (i, data) in FONT_FILES.iter().enumerate() {
            let face = ttf_parser::Face::parse(data, 0).unwrap_or_else(|e| panic!("font {i}: {e}"));
            let name = face.names().into_iter().filter(|n| n.name_id == 1).find_map(|n| n.to_string()).unwrap();
            let family = match i {
                SANS_AT..MONO_AT => "IBM Plex Sans",
                MONO_AT..SERIF_AT => "IBM Plex Mono",
                _ => SERIF,
            };
            assert!(name.starts_with(family), "font {i}: {name}");
        }
    }
}
