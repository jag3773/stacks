//! Pictures and other embeds: where they are in a line, and the size asked for.

use std::ops::Range;

use super::{
    destination,
    refs::reference,
    scan::{Found, What, scan_line},
};

/// The size asked for a picture, in pixels: `|300` or `|300x200`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Size {
    pub width: u32,
    pub height: Option<u32>,
}

impl Size {
    /// The size drawn of a picture of `natural` size where `widest` fits: the one asked for, or its own; a width alone
    /// keeps the proportions, and so does what is brought back to `widest`.
    pub fn drawn(asked: Option<Size>, natural: (f32, f32), widest: f32) -> (f32, f32) {
        let natural = (natural.0.max(1.), natural.1.max(1.));
        let (w, h) = match asked {
            Some(Size { width, height: Some(height) }) => (width as f32, height as f32),
            Some(Size { width, height: None }) => (width as f32, natural.1 * width as f32 / natural.0),
            None => natural,
        };
        let scale = (widest / w).min(1.);
        (w * scale, h * scale)
    }
}

/// `alt|300`: the size after the bar of the text of a picture.
pub(super) fn alt_size(alt: &str) -> Option<Size> {
    size(alt.rsplit_once('|')?.1)
}

/// `300` or `300x200`.
pub(super) fn size(text: &str) -> Option<Size> {
    let pixels = |text: &str| {
        let digits = (1..=5).contains(&text.len()) && text.bytes().all(|c| c.is_ascii_digit());
        text.parse().ok().filter(|n| digits && *n > 0)
    };
    match text.trim().split_once('x') {
        Some((width, height)) => Some(Size { width: pixels(width)?, height: Some(pixels(height)?) }),
        None => Some(Size { width: pixels(text.trim())?, height: None }),
    }
}

/// A picture, or any other embed, of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// From its `!` to its last bracket.
    pub range: Range<usize>,
    /// The file or the web address, with the `#…` that follows it.
    pub path: String,
    pub size: Option<Size>,
}

/// Every `![alt](path)` and `![[path]]` of the line, in order, code and comments aside.
pub fn images(line: &str) -> Vec<Image> {
    if !line.contains("![") {
        return Vec::new();
    }
    scan_line(line).into_iter().filter_map(|found| image_of(line, found)).collect()
}

fn image_of(line: &str, found: Found) -> Option<Image> {
    if let What::Image(parts) = &found.what
        && destination::is_outside(&line[parts.address.clone()])
    {
        let (path, size) = (line[parts.address.clone()].to_string(), alt_size(&line[parts.text.clone()]));
        return Some(Image { range: found.at, path, size });
    }
    if matches!(found.what, What::Link(_)) {
        return None;
    }
    let link = reference(line, found, false).filter(|link| link.embed && !link.target.is_empty())?;
    let anchor = link.anchor.map(|anchor| format!("#{anchor}")).unwrap_or_default();
    Some(Image { range: link.range, path: format!("{}{anchor}", link.target), size: link.size })
}

#[cfg(test)]
mod tests {
    use super::super::read;
    use super::*;

    #[test]
    fn a_picture_is_drawn_at_the_size_asked_for() {
        let drawn = |asked: Option<(u32, Option<u32>)>| {
            Size::drawn(asked.map(|(width, height)| Size { width, height }), (400., 200.), 500.)
        };
        assert_eq!(drawn(None), (400., 200.));
        assert_eq!(drawn(Some((100, None))), (100., 50.));
        // Larger than it is, as far as the page goes; stretched if both are given.
        assert_eq!(drawn(Some((450, None))), (450., 225.));
        assert_eq!(drawn(Some((1000, None))), (500., 250.));
        assert_eq!(drawn(Some((100, Some(100)))), (100., 100.));
        assert_eq!(Size::drawn(None, (0., 0.), 500.), (1., 1.));
    }

    #[test]
    fn pictures_have_a_size() {
        type Sized = (String, Option<(u32, Option<u32>)>);
        let one = |i: Image| -> Sized { (i.path, i.size.map(|s| (s.width, s.height))) };
        let sized = |line: &str| -> Vec<Sized> { images(line).into_iter().map(one).collect() };
        assert_eq!(
            sized("![[p.png|300]] ![[p.png|a cat|300x200]] ![alt|40](a%20b.png) ![alt](c.png) ![[d.png|0]]"),
            [
                ("p.png".into(), Some((300, None))),
                ("p.png".into(), Some((300, Some(200)))),
                ("a b.png".into(), Some((40, None))),
                ("c.png".into(), None),
                ("d.png".into(), None)
            ]
        );
        assert_eq!(
            sized("![x|9](https://x.org/a%2Fb.png) `![[no.png]]`"),
            [("https://x.org/a%2Fb.png".into(), Some((9, None)))]
        );
        assert_eq!(sized("![[Note#Part]] ![](my cat.png)"), [("Note#Part".into(), None), ("my cat.png".into(), None)]);
        // `[[a|300]]` is a link whose text is a number.
        assert_eq!(read("[[a|300]]").references[0].size, None);
        assert_eq!(read("| ![[p.png\\|300]] |").references[0].size, Some(Size { width: 300, height: None }));
    }
}
