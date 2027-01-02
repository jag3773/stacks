use gpui::{Bounds, IntoElement, canvas, fill, point, prelude::*, size};
use qrcode::{Color, EcLevel, QrCode};

use super::theme::Theme;

const MARGIN: usize = 4;

pub struct Squares {
    side: usize,
    dark: Vec<bool>,
}

pub fn squares(text: &str) -> Option<Squares> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L).ok()?;
    let dark = code.to_colors().into_iter().map(|color| color == Color::Dark).collect();
    Some(Squares { side: code.width(), dark })
}

pub fn draw_dark_on_light(code: std::rc::Rc<Squares>, wide: f32, t: Theme) -> impl IntoElement {
    let (darker, lighter) = if t.text.l < t.bg.l { (t.text, t.bg) } else { (t.bg, t.text) };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(fill(bounds, lighter));
            let one = bounds.size.width / (code.side + 2 * MARGIN) as f32;
            for (at, _) in code.dark.iter().enumerate().filter(|(_, dark)| **dark) {
                let (x, y) = ((at % code.side + MARGIN) as f32, (at / code.side + MARGIN) as f32);
                let from = point((one * x).round(), (one * y).round());
                let to = point((one * (x + 1.)).round(), (one * (y + 1.)).round());
                let square = Bounds::new(bounds.origin + from, size(to.x - from.x, to.y - from.y));
                window.paint_quad(fill(square, darker));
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
        assert!((0..7).all(|x| code.dark[x]) && !code.dark[7]);
        assert!(squares(&"x".repeat(5000)).is_none());
    }
}
