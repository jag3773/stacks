//! The body of a dialog: it scrolls, and follows the keys. GPUI does not scroll to what takes the focus, nor say
//! where it is.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, App, Bounds, InteractiveElement, Pixels, ScrollHandle, Window, canvas, div, prelude::*, px};

gpui::actions!(
    dialog,
    [
        /// Sent to what Tab just reached, for it to be seen.
        Reached
    ]
);

/// Where what was just reached is, on its way to the body around it.
#[derive(Default)]
struct At(Option<Bounds<Pixels>>);

impl gpui::Global for At {}

/// What Tab can reach inside a body.
pub trait Follow: InteractiveElement + ParentElement + Styled + Sized {
    fn followed(self) -> Self {
        let seat = Rc::new(Cell::new(Bounds::default()));
        let drawn = seat.clone();
        self.relative()
            .child(
                canvas(move |bounds, _, _| drawn.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full(),
            )
            .on_action(move |_: &Reached, _, cx| {
                cx.set_global(At(Some(seat.get())));
                cx.propagate();
            })
    }
}

impl<E: InteractiveElement + ParentElement + Styled> Follow for E {}

#[derive(IntoElement)]
pub struct Body(pub AnyElement);

impl RenderOnce for Body {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = window.use_keyed_state("dialog-scroll", cx, |_, _| ScrollHandle::new()).read(cx).clone();
        let moved = scroll.clone();
        div()
            .id("dialog-body")
            .debug_selector(|| "dialog-body".into())
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .on_action(move |_: &Reached, window, cx| {
                let Some(at) = cx.default_global::<At>().0.take() else { return };
                let (seen, room) = (moved.bounds(), px(8.));
                let mut offset = moved.offset();
                if at.top() < seen.top() + room {
                    offset.y += seen.top() + room - at.top();
                } else if at.bottom() > seen.bottom() - room {
                    offset.y -= at.bottom() - (seen.bottom() - room);
                }
                offset.y = offset.y.clamp(-moved.max_offset().y, px(0.));
                moved.set_offset(offset);
                window.refresh();
            })
            .child(self.0)
    }
}
