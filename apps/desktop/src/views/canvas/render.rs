use super::*;

impl Render for Canvas {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (this, focus) = (cx.entity(), self.focus.clone());
        let drawing = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    this.update(cx, |canvas, cx| {
                        let before = canvas.bounds.size;
                        canvas.paint(bounds, window, cx);
                        if before != bounds.size {
                            cx.notify();
                        }
                    })
                })
            },
        )
        .size_full();

        let (dock, cluster, zoom, drawer, bar, menu) = (
            self.bottom(cx),
            self.cluster(cx),
            self.zoom_box(cx),
            self.drawer(cx),
            self.selection_bar(cx),
            self.context_menu(cx),
        );

        input::keys(div(), cx, |this| this.editing.as_mut().map(|w| &mut w.field), Self::wrote)
            .size_full()
            .flex()
            .flex_col()
            .key_context(if self.editing.is_some() {
                crate::ui::keys::context::CANVAS_LINE
            } else {
                crate::ui::keys::context::CANVAS
            })
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_by(1.25, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_by(0.8, cx)))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| this.zoom_fit(cx)))
            .on_action(cx.listener(|this, _: &Erase, _, cx| this.erase(false, cx)))
            .on_action(cx.listener(|this, _: &EraseNext, _, cx| this.erase(true, cx)))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.nudge(-1., 0., cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.nudge(1., 0., cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.nudge(0., -1., cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.nudge(0., 1., cx)))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| {
                if this.editing.is_some() { this.vertical(false, true, cx) } else { this.nudge(0., -1., cx) }
            }))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| {
                if this.editing.is_some() { this.vertical(true, true, cx) } else { this.nudge(0., 1., cx) }
            }))
            .on_action(cx.listener(|this, _: &NextText, _, cx| this.next_text(cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &Duplicate, _, cx| this.duplicate(cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Paste, _, cx| {
                if (this.editing.is_some() || this.library.is_some())
                    && let Some(text) = cx.read_from_clipboard().and_then(|item: ClipboardItem| item.text())
                {
                    this.typed(&text, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| match (this.writing_id(), this.selected.as_slice()) {
                (None, _) if this.menu_open() => this.pick(cx),
                (Some(_), _) => this.typed("\n", cx),
                (None, &[id]) => this.start_editing(id, cx),
                _ => {}
            }))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                if this.editing.is_some() {
                    this.stop_editing(cx);
                } else if this.context.take().is_some() {
                    cx.notify();
                } else if this.library.is_some() {
                    this.library = None;
                    cx.notify();
                } else if this.relations || this.shapes {
                    (this.relations, this.shapes) = (false, false);
                    cx.notify();
                } else if this.tool != Tool::Select {
                    this.set_tool(Tool::Select, cx);
                } else if !this.selected.is_empty() {
                    this.selected.clear();
                    cx.notify();
                } else {
                    cx.propagate();
                }
            }))
            .child(
                div()
                    .id("d-canvas")
                    .flex_1()
                    .min_h_0()
                    .cursor(self.hand)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|this, e: &MouseDownEvent, _, _| this.drag = Drag::Pan { last: e.position }),
                    )
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::context_down))
                    .on_mouse_move(cx.listener(Self::mouse_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !hovered && (this.hover.is_some() || this.pointer.is_some()) {
                            (this.hover, this.pointer) = (None, None);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(MouseButton::Middle, cx.listener(|this, _, _, _| this.drag = Drag::None))
                    .on_scroll(cx.listener(Self::scroll))
                    .on_drop(cx.listener(|this, placing: &Placing, window, cx| {
                        this.place(placing.0, window.mouse_position(), cx)
                    }))
                    .relative()
                    .child(drawing)
                    .child(cluster)
                    .children(drawer)
                    .children(bar)
                    .child(zoom)
                    .child(dock)
                    .children(menu),
            )
    }
}
