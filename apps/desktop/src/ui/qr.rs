//! A short text as a QR code, to be photographed from the screen.

use gpui::{Bounds, IntoElement, canvas, fill, point, prelude::*, size};
use qrcode::{Color, EcLevel, QrCode};

use super::theme::Theme;

/// The white margin a reader needs, in squares.
const MARGIN: usize = 4;

/// The squares of a code, row by row.
pub struct Squares {
    side: usize,
    dark: Vec<bool>,
}

/// `None` if the text is too long for one code. The screen is clean: the lowest correction gives the largest squares.
pub fn squares(text: &str) -> Option<Squares> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L).ok()?;
    let dark = code.to_colors().into_iter().map(|color| color == Color::Dark).collect();
    Some(Squares { side: code.width(), dark })
}

/// Draws it in a square of `wide`: the darker of the theme's ink and paper on the lighter one, since many readers know
/// only dark on light.
pub fn draw(code: std::rc::Rc<Squares>, wide: f32, t: Theme) -> impl IntoElement {
    let (ink, paper) = if t.text.l < t.bg.l { (t.text, t.bg) } else { (t.bg, t.text) };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(fill(bounds, paper));
            let one = bounds.size.width / (code.side + 2 * MARGIN) as f32;
            for (at, _) in code.dark.iter().enumerate().filter(|(_, dark)| **dark) {
                let (x, y) = ((at % code.side + MARGIN) as f32, (at / code.side + MARGIN) as f32);
                // To the next one's edge, rounded once: no hairline between two squares.
                let from = point((one * x).round(), (one * y).round());
                let to = point((one * (x + 1.)).round(), (one * (y + 1.)).round());
                let square = Bounds::new(bounds.origin + from, size(to.x - from.x, to.y - from.y));
                window.paint_quad(fill(square, ink));
            }
        },
    )
    .size(t.px(wide))
    .flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pairing_code_fits_and_a_book_does_not() {
        let code = squares(&format!("stacks1:{}", "Ab9-".repeat(180))).unwrap();
        assert_eq!(code.dark.len(), code.side * code.side);
        // The corner mark every code has: a dark ring of seven.
        assert!((0..7).all(|x| code.dark[x]) && !code.dark[7]);
        assert!(squares(&"x".repeat(5000)).is_none());
    }
}
