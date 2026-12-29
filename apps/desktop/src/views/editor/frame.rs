//! The text of the note and the card of its properties, in one frame.

use super::*;
use gpui::{AnyElement, AvailableSpace, ContentMask};

/// Space above and under the card, at scale 1.
const ABOVE: f32 = 10.;
const UNDER: f32 = 14.;

/// The text of the note and its card, one over the other: the card is measured, the text laid out around it, then the
/// card is put in its room.
pub(super) struct Framed {
    pub(super) editor: Entity<Editor>,
    pub(super) text: AnyElement,
    pub(super) card: Option<AnyElement>,
}

impl Element for Framed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = self.editor.read(cx).theme;
        let mut height = px(0.);
        if let Some(card) = &mut self.card {
            let room = size(text_width(&theme, bounds.size.width).into(), AvailableSpace::MinContent);
            height = card.layout_as_root(room, window, cx).height + theme.px(ABOVE + UNDER);
        }
        self.editor.update(cx, |editor, _| editor.front.height = height);
        self.text.layout_as_root(bounds.size.map(AvailableSpace::Definite), window, cx);
        self.text.prepaint_at(bounds.origin, window, cx);
        let Some(card) = &mut self.card else { return };
        let (at, follow) = self.editor.update(cx, |editor, _| {
            let front = &mut editor.front;
            let at = match front.host.and_then(|host| editor.rows.get(host)) {
                Some(row) => editor.origin.y + row.y + row.height - row.card,
                None => editor.origin.y - front.height,
            };
            (point(editor.origin.x, at + theme.px(ABOVE)), std::mem::take(&mut front.follow))
        });
        window.with_content_mask(Some(ContentMask { bounds }), |window| card.prepaint_at(at, window, cx));
        // Drawn, the card knows where its cell is: the next drawing scrolls to it.
        if follow {
            let editor = self.editor.clone();
            window.on_next_frame(move |_, cx| editor.update(cx, |editor, cx| editor.follow_card(cx)));
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.text.paint(window, cx);
        if let Some(card) = &mut self.card {
            window.with_content_mask(Some(ContentMask { bounds }), |window| card.paint(window, cx));
        }
    }
}

impl Editor {
    /// Scrolls just enough for the cell of the card that has the keys to be in sight.
    fn follow_card(&mut self, cx: &mut Context<Self>) {
        let Some(cell) = self.property_card().and_then(|card| card.read(cx).cell_seen()) else { return };
        let (margin, view) = (px(24.), self.viewport);
        let by = if cell.top() < view.top() + margin {
            cell.top() - view.top() - margin
        } else if cell.bottom() > view.bottom() - FOOTER {
            cell.bottom() - view.bottom() + FOOTER
        } else {
            return;
        };
        self.scroll_y = (self.scroll_y + by).max(px(0.));
        cx.notify();
    }
}

/// Width of the column of text in a pane this wide.
pub(super) fn text_width(t: &Theme, pane: Pixels) -> Pixels {
    (pane - SIDE * 2.).min(t.page.measure(t.size)).max(px(40.))
}
