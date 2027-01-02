use super::*;

#[derive(Default)]
pub(super) struct BarState {
    pub(super) tools: Option<((u64, Range<usize>), Tools)>,
    pub(super) at: Option<Bar>,
    pub(super) open: bool,
    pub(super) swatches: bool,
}

pub(super) const BAR_WIDTH: f32 = 6. + 2. + 11. * 26. + 14. + 13. + 2. * 7.;

pub fn bar_fill(t: &Theme, open: bool) -> Hsla {
    if open { crate::ui::theme::blend(t.accent, t.bg, 0.2) } else { t.bg }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Bar {
    Inline(f32),
    Compact,
}

#[derive(Clone, Copy)]
pub(super) struct Tools {
    pub(super) styles: u16,
    pub(super) list: Option<ListStyle>,
    pub(super) table: bool,
}

impl Editor {
    #[cfg(test)]
    pub fn swatches_open(&self) -> bool {
        self.bar.swatches
    }

    pub(super) fn paint_with(&mut self, color: usize, cx: &mut Context<Self>) {
        let (open, close) = md::mark_signs(color);
        self.aligned(cx, |this, cx| {
            let parts = this.mark_parts();
            if parts.is_empty() {
                return;
            }
            let cuts: Vec<_> = parts.iter().map(|part| this.cut(part, md::HIGHLIGHT)).collect();
            this.push_undo(true);
            if cuts.iter().any(Option::is_none) {
                return this.restyle_parts(&parts, &cuts, &open, close, true, cx);
            }
            let same = cuts.iter().flatten().all(|(o, _)| this.content[o.clone()] == open);
            for (o, c) in cuts.into_iter().flatten().rev() {
                this.splice(c, if same { "" } else { close }, cx);
                this.splice(o, if same { "" } else { &open }, cx);
            }
        });
    }

    #[cfg(test)]
    pub fn bar_shown(&self) -> bool {
        match self.bar.at {
            Some(Bar::Inline(_)) => true,
            Some(Bar::Compact) => self.bar.open,
            None => false,
        }
    }

    pub fn bar_rise(&self) -> f32 {
        if self.bar.at != Some(Bar::Compact) || !self.bar.open {
            return 0.;
        }
        let room = (f32::from(self.viewport.size.width) / self.theme.ui - 42.).max(26.);
        36. + 26. * ((BAR_WIDTH / room).ceil() - 1.)
    }

    #[cfg(test)]
    pub fn bar_folded(&self) -> bool {
        self.bar.at == Some(Bar::Compact)
    }

    pub(super) fn bar_place(&mut self) -> Option<Bar> {
        let width = f32::from(self.viewport.size.width);
        if !self.theme.bar || !self.chrome.bar_here || width == 0. {
            return None;
        }
        let (u, bar) = (self.theme.ui, BAR_WIDTH * self.theme.ui);
        let x = width / 2. - bar / 2.;
        Some(if x >= 8. * u { Bar::Inline(x) } else { Bar::Compact })
    }

    pub(super) fn tools(&mut self) -> Tools {
        let key = (self.version, self.sel.clone());
        if let Some((known, tools)) = &self.bar.tools
            && *known == key
        {
            return *tools;
        }
        let line = self.line_range(self.sel.start);
        let one_line = self.sel.end <= line.end;
        let parts = if one_line || self.pick_cells().is_some() { self.mark_parts() } else { Vec::new() };
        let styles = if parts.is_empty() || parts.len() > 2000 {
            0
        } else {
            md::STYLES
                .into_iter()
                .filter(|&flag| parts.iter().all(|part| self.cut(part, flag).is_some()))
                .fold(0, |all, flag| all | flag)
        };
        let list = match md::classify(&self.content[line], false).0 {
            Kind::Bullet => Some(ListStyle::Bullet),
            Kind::Ordered => Some(ListStyle::Ordered),
            Kind::Task(_) => Some(ListStyle::Task),
            _ => None,
        };
        let tools = Tools { styles, list, table: self.in_table() };
        self.bar.tools = Some((key, tools));
        tools
    }

    #[cfg(test)]
    pub fn styles(&mut self) -> u16 {
        self.tools().styles
    }

    pub(super) fn swatches(&mut self, aligned: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme;
        let names = [
            tr("Yellow", "Jaune"),
            tr("Green", "Vert"),
            tr("Blue", "Bleu"),
            tr("Pink", "Rose"),
            tr("Purple", "Violet"),
        ];
        div()
            .debug_selector(|| "format-swatches".into())
            .ml(t.px(if aligned { 4. + 4. * 27. } else { 0. }))
            .flex_none()
            .h(t.px(30.))
            .px(t.px(7.))
            .flex()
            .items_center()
            .gap(t.px(5.))
            .rounded(t.large())
            .border_1()
            .border_color(t.border)
            .bg(t.panel)
            .occlude()
            .children((0..md::MARKS.len()).map(|i| {
                div()
                    .id(("swatch", i))
                    .debug_selector(move || format!("swatch-{i}"))
                    .size(t.px(18.))
                    .flex_none()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(crate::ui::theme::highlight_tint(i).opacity(0.8))
                    .border_1()
                    .border_color(t.border)
                    .hover(|s| s.border_color(t.accent))
                    .tooltip(crate::ui::widgets::tip(names[i], String::new(), t))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.bar.swatches = false;
                        this.each(cx, |this, cx| this.paint_with(i, cx));
                    }))
            }))
    }

    pub(super) fn format_bar(&mut self, mode: Bar, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let tools = self.tools();
        let width = f32::from(self.viewport.size.width);
        let (left, wide, inline) = match mode {
            Bar::Inline(x) => (x, BAR_WIDTH * t.ui, true),
            Bar::Compact => {
                let wide = (BAR_WIDTH * t.ui).min(width - 16. * t.ui);
                ((width / 2. - wide / 2.).clamp(8. * t.ui, (width - 8. * t.ui - wide).max(8. * t.ui)), wide, false)
            }
        };
        let swatches = self.bar.swatches.then(|| self.swatches(inline, cx));
        let on = tools.styles;
        let keys = |action: &dyn gpui::Action| crate::ui::keys::of(cx, action);
        let mut tips = vec![
            (tr("Bold", "Gras"), keys(&Bold)),
            (tr("Italic", "Italique"), keys(&Italic)),
            (tr("Underline", "Souligné"), keys(&Underline)),
            (tr("Strikethrough", "Barré"), keys(&Strike)),
            (tr("Highlight", "Surligné"), keys(&Highlight)),
            (tr("Code", "Code"), keys(&InlineCode)),
            (tr("Link", "Lien"), keys(&InsertLink)),
        ];
        let ops = [TableOp::RowBelow, TableOp::ColRight, TableOp::DeleteRow, TableOp::DeleteCol];
        if tools.table {
            tips.extend(ops.map(|op| (op.label(), String::new())));
        } else {
            tips.extend([
                (tr("Bulleted list", "Liste à puces"), keys(&ListBullet)),
                (tr("Numbered list", "Liste numérotée"), keys(&ListOrdered)),
                (tr("Task list", "Liste de tâches"), keys(&ListTask)),
                (tr("Table", "Tableau"), String::new()),
            ]);
        }
        let button = |i: usize, face: gpui::AnyElement, lit: bool| {
            let (label, keys) = tips[i].clone();
            div()
                .id(("format", i))
                .debug_selector(move || format!("format-{i}"))
                .size(t.px(26.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.small())
                .cursor_pointer()
                .text_size(t.font_body())
                .text_color(if lit { t.accent } else { t.soft })
                .when(lit, |d| d.bg(t.selection))
                .hover(|s| s.bg(t.hover).text_color(t.text))
                .active(|s| s.bg(t.pressed))
                .tooltip(crate::ui::widgets::tip(label, keys, t))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(face)
        };
        let icon = |path: &'static str, lit: bool| {
            gpui::svg()
                .path(path)
                .size(t.px(16.))
                .flex_none()
                .text_color(if lit { t.accent } else { t.soft })
                .into_any_element()
        };
        let lit = |flag: u16| on & flag != 0;
        let styled = |i: usize, flag: u16, face: gpui::AnyElement| {
            button(i, face, lit(flag)).on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.each(cx, |this, cx| this.mark(flag, cx));
            }))
        };
        let listed = |i: usize, style: ListStyle, path: &'static str| {
            let lit = tools.list == Some(style);
            button(i, icon(path, lit), lit).on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.restyle(if lit { ListStyle::Text } else { style }, cx);
            }))
        };
        let last = if tools.table {
            let paths = ["row-add.svg", "col-add.svg", "row-del.svg", "col-del.svg"];
            (0..4)
                .map(|n| {
                    button(7 + n, icon(paths[n], false), false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.table_op(ops[n], cx);
                        }))
                        .into_any_element()
                })
                .collect::<Vec<_>>()
        } else {
            vec![
                listed(7, ListStyle::Bullet, "list-bullet.svg").into_any_element(),
                listed(8, ListStyle::Ordered, "list-number.svg").into_any_element(),
                listed(9, ListStyle::Task, "list-task.svg").into_any_element(),
                button(10, icon("table.svg", false), false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.pick_table(cx);
                    }))
                    .into_any_element(),
            ]
        };
        let separator = || div().w(t.px(1.)).h(t.px(14.)).mx(t.px(3.)).bg(t.border);
        let bar = div()
            .debug_selector(|| "format-bar".into())
            .when(!inline, |d| d.w_full())
            .min_h(t.px(30.))
            .px(t.px(3.))
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(t.px(1.))
            .rounded(t.band())
            .border_1()
            .border_color(t.border)
            .bg(t.bg)
            .shadow(t.floating())
            .occlude()
            .child(styled(0, md::BOLD, div().font_weight(FontWeight::BOLD).child("B").into_any_element()))
            .child(styled(1, md::ITALIC, div().italic().child("I").into_any_element()))
            .child(styled(2, md::UNDER, div().underline().child("U").into_any_element()))
            .child(styled(3, md::STRIKE, div().line_through().child("S").into_any_element()))
            .child(styled(
                4,
                md::HIGHLIGHT,
                div()
                    .px(t.px(4.))
                    .rounded(t.small())
                    .bg(t.highlight(0))
                    .text_color(t.text)
                    .child("H")
                    .into_any_element(),
            ))
            .child(
                div()
                    .id("format-colors")
                    .debug_selector(|| "format-colors".into())
                    .w(t.px(14.))
                    .h(t.px(26.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.small())
                    .cursor_pointer()
                    .when(self.bar.swatches, |d| d.bg(t.selection))
                    .hover(|s| s.bg(t.hover))
                    .tooltip(crate::ui::widgets::tip(tr("Highlight color", "Couleur du surlignage"), String::new(), t))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.bar.swatches = !this.bar.swatches;
                        cx.notify();
                    }))
                    .child(gpui::svg().path("chevron-down.svg").size(t.px(10.)).flex_none().text_color(t.soft)),
            )
            .child(separator())
            .child(styled(5, md::CODE, icon("code.svg", lit(md::CODE))))
            .child(button(6, icon("link.svg", false), false).on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.link(cx);
            })))
            .child(separator())
            .children(last);
        div()
            .absolute()
            .bottom(if inline { px(16.) } else { px(16.) + t.px(36.) })
            .left(px(left))
            .when(!inline, |d| d.w(px(wide)))
            .flex()
            .flex_col()
            .items_start()
            .gap(t.px(6.))
            .children(swatches)
            .child(bar)
    }

    pub(super) fn bar_toggle(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme;
        let open = self.bar.open;
        let left = f32::from(self.viewport.size.width) / 2. - 15. * t.ui;
        crate::ui::widgets::popover(t)
            .id("format-toggle")
            .debug_selector(|| "format-toggle".into())
            .absolute()
            .bottom_4()
            .left(px(left))
            .size(t.px(30.))
            .flex()
            .items_center()
            .justify_center()
            .bg(bar_fill(&t, open))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .occlude()
            .tooltip(crate::ui::widgets::tip(tr("Formatting", "Mise en forme"), String::new(), t))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.bar.open = !this.bar.open;
                this.bar.swatches = false;
                cx.notify();
            }))
            .child(gpui::svg().path("format.svg").size(t.px(16.)).flex_none().text_color(if open {
                t.accent
            } else {
                t.soft
            }))
    }
}
