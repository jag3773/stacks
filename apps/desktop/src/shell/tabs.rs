use super::*;

pub(super) const TAB_BAR: f32 = 43.;

#[derive(Clone)]
pub(super) struct TabDragged {
    pub tab: usize,
    name: String,
    theme: Theme,
}

impl Render for TabDragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        crate::ui::widgets::floating(t)
            .px(t.px(10.))
            .py(t.px(5.))
            .max_w(t.px(220.))
            .truncate()
            .rounded(t.tab())
            .text_size(t.font_body())
            .text_color(t.text)
            .child(self.name.clone())
    }
}

impl Shell {
    pub(super) fn tab_name(&self, tab: usize, cx: &App) -> String {
        let pane = &self.panes[tab];
        if pane.settings() {
            return tr("Settings", "Réglages").to_string();
        }
        match pane.tool() {
            Some(Mode::Graph) => return tr("Graph", "Graphe").to_string(),
            Some(_) => return tr("Calendar", "Calendrier").to_string(),
            None => {}
        }
        if let Some(page) = pane.health() {
            return page.title().to_string();
        }
        if let Some(listing) = pane.listing() {
            return match nav::tag_of(listing.of()) {
                Some(tag) => format!("#{tag}"),
                None => vault::stem(listing.of()),
            };
        }
        if let Some(path) = pane.displayed_path() {
            if pane.list_view().is_some() && self.library_list().as_deref() == Some(path) {
                return tr("Library", "Bibliothèque").to_string();
            }
            return vault::stem(path);
        }
        let first = pane.editor.read(cx).text().lines().next().unwrap_or_default().trim_start_matches('#').trim();
        match first.is_empty() {
            true => tr("New note", "Nouvelle note").to_string(),
            false => first.chars().take(80).collect(),
        }
    }

    pub(super) fn tab_labels(&self, group: usize, cx: &App) -> Vec<String> {
        let tabs = &self.groups[group].tabs;
        let names: Vec<String> = tabs.iter().map(|&tab| self.tab_name(tab, cx)).collect();
        tabs.iter()
            .zip(&names)
            .map(|(&tab, name)| {
                let pane = &self.panes[tab];
                let twin = names.iter().filter(|other| *other == name).count() > 1;
                let folder = pane.displayed_path().and_then(|p| p.parent()).and_then(|p| p.file_name());
                match folder.filter(|_| twin) {
                    Some(folder) => format!("{name} · {}", folder.to_string_lossy()),
                    None => name.clone(),
                }
            })
            .collect()
    }

    fn aim_tab(&mut self, aim: Option<(usize, usize)>, cx: &mut Context<Self>) {
        if aim != self.tab_aim {
            self.tab_aim = aim;
            if aim.is_some() {
                self.pane_aim = None;
            }
            cx.notify();
        }
    }

    pub(super) fn close_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.len() == 1 {
            self.pane_mut().preview = false;
            return self.close_tabs(&[tab], None, window, cx);
        }
        let keep = (self.active != tab).then_some(self.active);
        self.active = tab;
        if !self.close_pane(window, cx) {
            return;
        }
        if let Some(keep) = keep {
            self.focus_pane(if keep > tab { keep - 1 } else { keep }, window, cx);
        }
    }

    pub(super) fn close_other_tabs(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let others: Vec<usize> = self.groups[self.group_of(tab)].tabs.iter().copied().filter(|t| *t != tab).collect();
        self.close_tabs(&others, Some(tab), window, cx);
    }

    pub(super) fn close_tabs_in_pane(&mut self, group: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = self.groups[group].tabs.clone();
        let keep = (self.group_of(self.active) != group).then_some(self.active);
        self.close_tabs(&tabs, keep, window, cx);
    }

    pub(super) fn close_all_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all: Vec<usize> = (0..self.panes.len()).collect();
        self.close_tabs(&all, None, window, cx);
    }

    fn list_tabs(&mut self, group: usize, window: &mut Window, cx: &mut Context<Self>) {
        let names = self.tab_labels(group, cx);
        let ids: Vec<_> = self.groups[group].tabs.iter().map(|&tab| self.panes[tab].editor.entity_id()).collect();
        let shown = self.groups[group].tabs.iter().position(|tab| *tab == self.groups[group].shown).unwrap_or(0);
        let theme = self.theme;
        let palette =
            cx.new(|cx| Palette::choose(tr("Open tabs", "Onglets ouverts"), names, "", theme, cx).select(shown));
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            if matches!(event, PaletteEvent::Preview(_)) {
                return;
            }
            let chosen = palette.read(cx).chosen().filter(|_| matches!(event, PaletteEvent::Submit(_)));
            let tab = chosen
                .and_then(|at| ids.get(at))
                .and_then(|id| this.panes.iter().position(|pane| pane.editor.entity_id() == *id));
            this.palette = None;
            this.focus_pane(tab.unwrap_or(this.active), window, cx);
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    pub(super) fn render_tabs(&mut self, group: usize, client: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let tabs = self.groups[group].tabs.clone();
        let shown = self.groups[group].shown;
        if self.groups[group].seen != Some(shown)
            && let Some(at) = tabs.iter().position(|tab| *tab == shown)
        {
            let scroll = &self.groups[group].scroll;
            scroll.scroll_to_item(at);
            if scroll.bounds_for_item(at).is_some() {
                self.groups[group].seen = Some(shown);
            } else {
                let me = cx.entity();
                cx.defer(move |cx| me.update(cx, |_, cx| cx.notify()));
            }
        }
        let active = self.group() == group;
        let labels = self.tab_labels(group, cx);
        let hovered = self.tab_hover;
        let aim = self.tab_aim.filter(|(over, _)| *over == group).map(|(_, at)| at);
        let count = tabs.len();
        let bare = self.panes.len() == 1 && !self.pane().preview && self.spare_tab(cx);
        let line =
            move || div().absolute().top_0().bottom_0().w(t.px(2.)).bg(t.accent).debug_selector(|| "tab-aim".into());
        let cells = tabs.iter().zip(labels).enumerate().map(|(at, (&tab, label))| {
            let pane = &self.panes[tab];
            let (on, over) = (tab == shown, hovered == Some(tab));
            let slot = div().size(t.px(16.)).flex_none().flex().items_center().justify_center();
            let dirty = pane.dirty || pane.canvas_dirty || pane.sheet().is_some_and(|sheet| sheet.read(cx).is_dirty());
            let slot = match ((over || on && !dirty) && !bare, dirty) {
                (true, _) => slot.child(
                    div()
                        .id(("tab-close", tab))
                        .debug_selector(move || format!("tab-close-{tab}"))
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(t.small())
                        .hover(|s| s.bg(t.hover))
                        .child(svg().path("close.svg").size(t.px(12.)).text_color(t.soft))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| this.close_tab(tab, window, cx))),
                ),
                (false, true) => slot.child(div().size(t.px(6.)).rounded_full().bg(t.soft)),
                (false, false) => slot,
            };
            div()
                .id(("tab", tab))
                .debug_selector(move || format!("tab-{tab}"))
                .relative()
                .flex_none()
                .max_w(t.px(200.))
                .h_full()
                .pl(t.px(12.))
                .pr(t.px(8.))
                .flex()
                .items_center()
                .gap(t.px(6.))
                .cursor_pointer()
                .text_color(if on || over { t.text } else { t.soft })
                .when(on, |d| {
                    d.font_weight(gpui::FontWeight::SEMIBOLD).child(
                        div()
                            .debug_selector(move || format!("tab-line-{group}"))
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(t.px(2.))
                            .bg(if active { t.signal } else { t.dim }),
                    )
                })
                .when(pane.preview, |d| d.italic())
                .child(div().min_w_0().truncate().child(label.clone()))
                .child(slot)
                .when(aim == Some(at), |d| d.child(line().left_0()))
                .when(aim == Some(count) && at + 1 == count, |d| d.child(line().right_0()))
                .on_drag(TabDragged { tab, name: label, theme: t }, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                .on_drag_move(cx.listener(move |this, e: &gpui::DragMoveEvent<TabDragged>, _, cx| {
                    let p = e.event.position;
                    if e.bounds.contains(&p) {
                        this.aim_tab(Some((group, at + usize::from(p.x > e.bounds.center().x))), cx);
                    }
                }))
                .on_hover(cx.listener(move |this, hover: &bool, _, cx| {
                    let now = if *hover { Some(tab) } else { this.tab_hover.filter(|t| *t != tab) };
                    if now != this.tab_hover {
                        this.tab_hover = now;
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| this.focus_pane(tab, window, cx)),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, window, cx| this.close_tab(tab, window, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.show_menu(nav::Menu::on_tab(e.position, tab), window, cx);
                    }),
                )
        });
        let corner = client && group == self.corner_group();
        let scroll = self.groups[group].scroll.clone();
        let (more, me) = (scroll.max_offset().x > px(0.), cx.entity());
        let place = tabs.iter().position(|tab| *tab == shown);
        div()
            .id(("tabs", group))
            .debug_selector(move || format!("tabs-{group}"))
            .flex_none()
            .w_full()
            .h(t.px(TAB_BAR))
            .pl(t.px(12.))
            .flex()
            .border_b_1()
            .border_color(t.border)
            .text_size(t.font_body())
            .when(corner, |d| d.pr(t.px(render::PILL_ROOM)))
            .on_drag_move(cx.listener(move |this, e: &gpui::DragMoveEvent<TabDragged>, _, cx| {
                let mine = this.tab_aim.is_some_and(|(over, _)| over == group);
                match e.bounds.contains(&e.event.position) {
                    true if !mine => this.aim_tab(Some((group, count)), cx),
                    false if mine => this.aim_tab(None, cx),
                    _ => {}
                }
            }))
            .on_drop(cx.listener(move |this, dragged: &TabDragged, window, cx| {
                if let Some((_, at)) = this.tab_aim.take().filter(|(over, _)| *over == group) {
                    this.place_tab(dragged.tab, pane::Place::Bar(group, at), window, cx);
                }
            }))
            .child(
                div()
                    .id(("tabs-row", group))
                    .debug_selector(move || format!("tabs-row-{group}"))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(t.px(4.))
                    .overflow_x_scroll()
                    .track_scroll(&self.groups[group].scroll)
                    .children(cells)
                    .child(
                        div()
                            .debug_selector(move || format!("tabs-free-{group}"))
                            .flex_1()
                            .h_full()
                            .when(client, |d| d.map(crate::ui::widgets::drag_window)),
                    ),
            )
            .child(
                gpui::canvas(
                    move |_, window, cx| {
                        let now = place
                            .and_then(|at| scroll.bounds_for_item(at))
                            .map(|tab| (tab.size.width, scroll.bounds().size.width));
                        let before = window.with_global_id("tab-shown".into(), |id, window| {
                            window.with_element_state(id, |before, _| (before.flatten(), now))
                        });
                        let resized = now.is_some() && before != now;
                        if let Some(at) = place.filter(|_| resized) {
                            scroll.scroll_to_item(at);
                        }
                        if resized || (scroll.max_offset().x > px(0.)) != more {
                            cx.defer(move |cx| me.update(cx, |_, cx| cx.notify()));
                        }
                    },
                    |_, _, _, _| (),
                )
                .absolute(),
            )
            .when(more, |d| {
                d.child(
                    div().flex_none().h_full().px(t.px(4.)).flex().items_center().child(
                        crate::ui::widgets::button(("tabs-more", group), "chevron-down.svg", false, t)
                            .debug_selector(move || format!("tabs-more-{group}"))
                            .tooltip(crate::ui::widgets::tip(tr("Open tabs", "Onglets ouverts"), String::new(), t))
                            .on_click(cx.listener(move |this, _, window, cx| this.list_tabs(group, window, cx))),
                    ),
                )
            })
    }
}
