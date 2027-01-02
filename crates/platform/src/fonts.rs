pub type Fonts = (&'static str, &'static str);

pub const APP_FONTS: Fonts = ("Inter", "JetBrains Mono NL");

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

pub const SANS_AT: usize = 0;
pub const MONO_AT: usize = 4;
pub const TITLE_AT: usize = 8;

pub const TITLE: &str = "Space Grotesk";

#[cfg(test)]
mod tests {
    use super::*;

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
