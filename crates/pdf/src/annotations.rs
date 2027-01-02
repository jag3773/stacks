use crate::{RawAnnotation, handles::Page};

const NO_VIEW: i32 = 1 << 5;
const ICON: f64 = 22.;

pub fn read(page: &Page) -> Vec<RawAnnotation> {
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
            rect = [rect[0], rect[3] - ICON, rect[0] + ICON, rect[3]];
        }
        hidden.push(
            a.flags() & NO_VIEW != 0
                || quads.is_empty() && matches!(subtype, "Highlight" | "Underline" | "Squiggly" | "StrikeOut"),
        );
        let read = RawAnnotation {
            index,
            subtype,
            rect,
            quads,
            color: a.has("C").then(|| a.color()).flatten(),
            contents: a.text("Contents"),
            in_reply_to: a.has("IRT").then(|| a.linked("IRT")).flatten(),
            author: text("T"),
            modified: text("M"),
            name: text("NM"),
        };
        listed.push((read, a.text("RT") == "Group"));
    }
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
