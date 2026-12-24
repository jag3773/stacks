//! The annotations of a page, as PDF.js lists them.

use crate::{RawAnnotation, handles::Page};

/// The NoView flag: the annotation is not shown on screen.
const NO_VIEW: i32 = 1 << 5;
/// PDF.js draws a sticky note that has no drawing of its own as an icon of this size.
const ICON: f64 = 22.;

pub fn read(page: &Page) -> Vec<RawAnnotation> {
    // An annotation, and whether it only repeats the one it replies to.
    let mut listed: Vec<(RawAnnotation, bool)> = Vec::new();
    let mut hidden = Vec::new();
    for index in 0..page.annotation_count() {
        let Some(a) = page.annotation(index) else { continue };
        let text = |key| a.has(key).then(|| a.text(key));
        let subtype = subtype(a.subtype());
        let quads = a.quads();
        let mut rect = a.rect();
        if a.has("AP") {
            a.drop_appearance();
        } else if subtype == "Text" {
            // Hung from the note's top left corner. The plugin makes the block ID from this box.
            rect = [rect[0], rect[3] - ICON, rect[0] + ICON, rect[3]];
        }
        // PDF.js leaves out a mark on text that does not say which text, and what is not to be seen.
        hidden.push(
            a.flags() & NO_VIEW != 0
                || quads.is_empty() && matches!(subtype, "Highlight" | "Underline" | "Squiggly" | "StrikeOut"),
        );
        let read = RawAnnotation {
            index,
            subtype,
            rect,
            quads,
            // PDFium makes a colour up when the file gives none.
            color: a.has("C").then(|| a.color()).flatten(),
            contents: a.text("Contents"),
            in_reply_to: a.has("IRT").then(|| a.linked("IRT")).flatten(),
            author: text("T"),
            modified: text("M"),
            name: text("NM"),
        };
        listed.push((read, a.text("RT") == "Group"));
    }
    // A member of a group shows the comment and the colour of the annotation it is grouped with.
    let heads: Vec<_> = listed.iter().map(|(a, _)| (a.index, a.contents.clone(), a.color)).collect();
    for (a, grouped) in &mut listed {
        let head = heads.iter().find(|(index, ..)| *grouped && a.in_reply_to == Some(*index));
        if let Some((_, contents, color)) = head {
            a.contents = contents.clone();
            a.color = *color;
        }
    }
    listed.into_iter().zip(hidden).filter(|(_, hidden)| !hidden).map(|((a, _), _)| a).collect()
}

/// The name of a kind of annotation, from its number in `fpdf_annot.h`.
fn subtype(number: i32) -> &'static str {
    match number {
        1 => "Text",
        2 => "Link",
        3 => "FreeText",
        4 => "Line",
        5 => "Square",
        6 => "Circle",
        7 => "Polygon",
        8 => "PolyLine",
        9 => "Highlight",
        10 => "Underline",
        11 => "Squiggly",
        12 => "StrikeOut",
        13 => "Stamp",
        14 => "Caret",
        15 => "Ink",
        16 => "Popup",
        17 => "FileAttachment",
        20 => "Widget",
        _ => "Other",
    }
}
