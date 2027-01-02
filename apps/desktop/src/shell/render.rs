use super::*;
use platform::config;

pub(super) fn badge_label(count: usize) -> String {
    if count > 9 { "9+".into() } else { count.to_string() }
}

pub(super) const SHADOW: Pixels = px(10.);
pub(super) const PILL_ROOM: f32 = 124.;

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let (client, framed) = self.frame_of(window);
        let pill = self.render_window_controls(window, cx);

        let body = div().flex_1().min_h_0().relative();
        let body = if self.vault.is_none() {
            self.render_welcome(body, cx)
        } else {
            let active = self.active;
            let (mut areas, mut comments, alone) = (Vec::new(), None, self.alone());
            for group in 0..self.groups.len() {
                if alone.is_some_and(|alone| alone != group) {
                    areas.push(None);
                    continue;
                }
                let pane = self.groups[group].shown;
                let (area, said) = self.in_pane(pane, |this| this.render_pane(pane, group, pane == active, window, cx));
                let status = self.in_pane(pane, |this| this.render_status(group, cx));
                let tabs = self.render_tabs(group, client, cx);
                let lit = pane == active && alone.is_none() && self.groups.len() > 1;
                areas.push(Some(self.pane_sheet(group, lit, tabs, area, status)));
                if pane == active {
                    comments = said;
                }
            }
            let tree = match alone {
                Some(group) => Node::Pane(group),
                None => self.layout.clone(),
            };
            let panes = self.render_layout(&tree, &mut Vec::new(), &mut areas, cx);
            let (area, me, crowded) = (self.pane_box.clone(), cx.entity(), self.crowded_in(self.pane_box.get().size));
            let (many, rects): (_, Vec<_>) =
                (self.groups.len() > 1, self.layout.rects().into_iter().map(|(_, r)| r).collect());
            let note = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .relative()
                .flex()
                .child(
                    gpui::canvas(
                        move |bounds, _, cx| {
                            area.set(bounds);
                            if pane::crowded(many, &rects, bounds.size) != crowded {
                                cx.defer(move |cx| me.update(cx, |_, cx| cx.notify()));
                            }
                        },
                        |_, _, _, _| (),
                    )
                    .absolute()
                    .size_full(),
                )
                .child(panes);
            let state = self.panes_state();
            if state != self.panes_saved {
                self.keep(config::File::Panes, &state, cx);
                self.panes_saved = state;
            }
            let docks = self.render_nav(window, cx);
            let docked = self.render_right_dock(window, cx);
            body.flex()
                .pt(nav::GAP)
                .pr(nav::GAP)
                .pb(nav::GAP)
                .child(docks)
                .when(self.nav.panel() != Panel::Full, |d| d.child(note).children(comments).children(docked))
                .children(self.palette.clone())
                .children(self.render_dialog())
        };
        let toasts = self.render_toasts(cx);
        let toasts = div()
            .absolute()
            .bottom(px(54.))
            .left_4()
            .right_4()
            .flex()
            .flex_col()
            .items_end()
            .gap_2()
            .text_left()
            .children(toasts);
        let body = body.child(toasts);

        let content = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(t.ground)
            .text_color(t.text)
            .font_family(t.sans)
            .when(framed, |d| {
                d.rounded(crate::ui::theme::frame_radius())
                    .border_1()
                    .border_color(t.border)
                    .shadow(crate::ui::theme::frame_shadow(SHADOW / 2.))
            })
            .track_focus(&self.focus)
            .map(|d| command_table::register(d, cx))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                this.move_glance(e.position, cx);
                if let Some((path, border)) = this.pane_drag.clone() {
                    match e.pressed_button == Some(MouseButton::Left) {
                        true => this.drag_border(&path, border, e.position),
                        false => this.pane_drag = None,
                    }
                    cx.notify();
                }
                if this.nav.right_dragging() {
                    match e.pressed_button == Some(MouseButton::Left) {
                        true => this.drag_right(e.position.x, cx),
                        false => this.settle_nav(window, cx),
                    }
                }
                if !this.nav.dragging() {
                } else if e.pressed_button == Some(MouseButton::Left) {
                    this.drag_nav(e.position.x, cx)
                } else {
                    this.settle_nav(window, cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if this.pane_drag.take().is_some() {
                        cx.notify();
                    }
                    if this.nav.dragging() || this.nav.right_dragging() {
                        this.settle_nav(window, cx)
                    }
                }),
            )
            .capture_any_mouse_up(cx.listener(|_, _, window, cx| {
                if cx.has_active_drag() {
                    cx.defer_in(window, |this, _, cx| {
                        this.release_drag_aims(cx);
                        cx.notify();
                    });
                }
            }))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                if !this.glance.over {
                    this.close_glance(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.travel(false, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| this.travel(true, window, cx)),
            )
            .key_context(crate::ui::keys::context::SHELL)
            .child(body)
            .children(self.render_update_banner(cx))
            .when(client, |d| d.child(pill))
            .children(self.render_menu(window, cx))
            .children(self.render_icons(window, cx))
            .children(self.render_glance(window, cx))
            .children(self.render_drop_chip(window.viewport_size()))
            .when(self.help.open, |d| d.child(self.render_help(window.viewport_size().height < px(420.), cx)));

        div()
            .size_full()
            .when(client, |d| {
                d.capture_any_mouse_down(|e, window, cx| {
                    if e.button == MouseButton::Left && e.modifiers.alt {
                        window.start_window_move();
                        cx.stop_propagation();
                    }
                })
            })
            .when(framed, |d| {
                d.p(SHADOW)
                    .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                        let edge = resize_edge(e.position, window.viewport_size());
                        if edge != this.edge {
                            this.edge = edge;
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, _| {
                            if let Some(edge) = this.edge {
                                window.start_window_resize(edge)
                            }
                        }),
                    )
                    .when_some(self.edge, |d, edge| {
                        d.cursor(match edge {
                            ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
                            ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
                            ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
                            ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
                        })
                    })
            })
            .child(content)
    }
}

impl Shell {
    pub(super) fn focus_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_after_change(window, cx);
        let me = cx.entity();
        cx.defer(move |cx| me.update(cx, |_, cx| cx.notify()));
    }

    pub(super) fn sync_after_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(template) = self.template.take() {
            self.new_diagram_from(template, window, cx);
        }
        if std::mem::take(&mut self.grab) {
            self.focus_pane(self.active, window, cx);
        } else if let Some(pane) =
            self.groups.iter().map(|group| group.shown).find(|&pane| self.panes[pane].zone.contains_focused(window, cx))
        {
            self.active = pane;
        } else if (0..self.panes.len())
            .any(|tab| !self.groups.iter().any(|group| group.shown == tab) && self.tab_has_focus(tab, window, cx))
        {
            self.focus_pane(self.active, window, cx);
        }
        self.show_active(cx);
        if self.pane().editor.focus_handle(cx).is_focused(window) {
            self.keep_preview();
        }
        self.settle_titles(window, cx);
        self.look(cx);
        self.load_fronts(cx);
        self.load_property_names(cx);
        self.settle_lists(window, cx);
        self.track(cx);
        let title = match self.vault {
            Some(_) => self.tab_name(self.active, cx),
            None => "Stacks".to_string(),
        };
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
        self.sync_window(window);
        self.each_shown_pane(|this, active| this.settle_pane(active, window, cx));
        self.count_library(cx);
        self.check_library(cx);
        self.start_automation(window, cx);
        self.release_drag_aims(cx);
        if self.vault.is_some() {
            self.sync_docks(window, cx);
        }
        if self.vault.is_some() {
            let state = self.panes_state();
            if state != self.panes_saved {
                self.keep(config::File::Panes, &state, cx);
                self.panes_saved = state;
            }
        }
        self.hold_dialog(window, cx);
    }

    fn each_shown_pane(&mut self, mut act: impl FnMut(&mut Self, bool)) {
        if self.vault.is_none() {
            return;
        }
        let active = self.active;
        let alone = self.alone();
        for group in 0..self.groups.len() {
            if alone.is_some_and(|alone| alone != group) {
                continue;
            }
            let pane = self.groups[group].shown;
            self.in_pane(pane, |this| act(this, pane == active));
        }
    }

    fn settle_pane(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane().editor.focus_handle(cx).is_focused(window) {
            if !self.set_file(None, cx) {
                self.focus_pane(self.active, window, cx);
            }
            self.pane_mut().clear_cover();
        }
        if self.pane().tool().is_some() && self.pane().editor.focus_handle(cx).is_focused(window) {
            window.focus(&self.pane().zone, cx);
        }
        if self.pane().settings() && self.pane().editor.focus_handle(cx).is_focused(window) {
            window.focus(&self.settings.focus, cx);
        }
        let board = self.board_shown(cx);
        let said: Vec<(String, String, usize, usize, usize, String)> = match self.pane().shows_note() && !board {
            true => markdown::all_comments(self.pane().editor.read(cx).text())
                .into_iter()
                .map(|n| {
                    (
                        n.noted.into(),
                        n.said.into(),
                        n.at,
                        n.inside,
                        n.end,
                        n.scope.map_or(String::new(), |s| s.to_string()),
                    )
                })
                .collect(),
            false => Vec::new(),
        };
        let caret = self.pane().editor.read(cx).position();
        let here = said.iter().position(|n| n.2 <= caret && caret <= n.4);
        self.pane_mut().here = here;
        self.pane_mut().said = said;
        if active && here != self.comments_seen {
            self.comments_seen = here;
            if let Some(i) = here {
                self.comments_scroll.scroll_to_item(i + 1);
            }
        }
        if board && self.pane().editor.focus_handle(cx).is_focused(window) {
            window.focus(self.pane().board.focus(), cx);
        }
        if active && !self.pane().listed() && window.focused(cx).is_none() {
            window.focus(&self.pane().editor.focus_handle(cx), cx);
        }
        if !board {
            self.pane_mut().board.close_field();
            if self.pane().board.focus().is_focused(window) {
                window.focus(&self.pane().editor.focus_handle(cx), cx);
            }
        }
        let talk = !self.pane().said.is_empty();
        self.pane().editor.update(cx, |e, _| e.set_chrome(Chrome { bar_here: active }));
        self.place_note(cx);
        self.give_vim(cx);
        if active {
            let panel = if self.nav.panel() == Panel::Split { self.split_width() + nav::DIVIDER } else { px(0.) };
            let room = (self.nav.total() - self.rail_width() - panel - nav::NOTE_MIN).min(px(270.));
            self.nav.set_aside(if talk && !self.comments_shut && room >= px(140.) { px(270.) } else { px(0.) });
        }
    }

    pub(super) fn release_drag_aims(&mut self, cx: &mut Context<Self>) {
        #[cfg(test)]
        let dragging = cx.has_active_drag() || self.keep_aim;
        #[cfg(not(test))]
        let dragging = cx.has_active_drag();
        if dragging {
            return;
        }
        (self.pane_aim, self.tab_aim, self.tool_aim, self.tool_drag) = (None, None, None, false);
        if self.drop_aim.is_some() {
            self.aim_drop(None, cx);
        }
        for pane in &mut self.panes {
            pane.board.set_drag(None);
        }
    }

    fn frame_of(&self, window: &Window) -> (bool, bool) {
        let tiling = match window.window_decorations() {
            Decorations::Client { tiling } => Some(tiling),
            Decorations::Server => None,
        };
        #[cfg(test)]
        let tiling = tiling.or(self.client.then(Default::default));
        let framed = tiling.is_some_and(|t| !t.is_tiled()) && !window.is_maximized() && !window.is_fullscreen();
        (tiling.is_some(), framed)
    }

    fn sync_window(&mut self, window: &mut Window) {
        window.set_rem_size(self.theme.px(16.));
        let (client, framed) = self.frame_of(window);
        let inset = if framed { SHADOW } else { px(0.) };
        window.set_client_inset(inset);
        let total = window.viewport_size().width - inset * 2. - if self.vault.is_some() { nav::GAP } else { px(0.) };
        self.nav.set_frame(inset, total);
        self.nav.set_native_bar(!client);
    }
}

pub(super) fn resize_edge(pos: Point<Pixels>, size: Size<Pixels>) -> Option<ResizeEdge> {
    let m = SHADOW;
    let (left, right) = (pos.x < m, pos.x > size.width - m);
    let (top, bottom) = (pos.y < m, pos.y > size.height - m);
    Some(match (top, bottom, left, right) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (true, _, _, true) => ResizeEdge::TopRight,
        (_, true, true, _) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Top,
        (_, true, ..) => ResizeEdge::Bottom,
        (_, _, true, _) => ResizeEdge::Left,
        (_, _, _, true) => ResizeEdge::Right,
        _ => return None,
    })
}

impl Shell {
    pub(super) fn render_window_controls(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let controls = window.window_controls();
        div()
            .absolute()
            .top(nav::GAP)
            .right_2()
            .h(t.px(tabs::TAB_BAR))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .occlude()
            .debug_selector(|| "window-pill".into())
            .map(drag_window)
            .when(controls.minimize, |d| {
                d.child(
                    icon_button("minimize", "minimize.svg", t.hover, t)
                        .on_click(|_, window, _| window.minimize_window()),
                )
            })
            .when(controls.maximize, |d| {
                let icon = if window.is_maximized() { "restore.svg" } else { "maximize.svg" };
                d.child(icon_button("maximize", icon, t.hover, t).on_click(|_, window, _| window.zoom_window()))
            })
            .child(icon_button("close", "close.svg", t.danger_hover(), t).on_click(cx.listener(
                |this, _, window, cx| {
                    if this.may_close_window(window, cx) {
                        this.keep_size(Some(window));
                        window.remove_window();
                    }
                },
            )))
    }

    pub(super) fn render_welcome(&self, body: Div, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        body.drag_over::<gpui::ExternalPaths>(move |style, _, _, _| style.bg(t.selection))
                .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                    if let Some(dir) = paths.paths().iter().find(|p| p.is_dir()) {
                        this.switch_to(dir.clone(), window, cx);
                    }
                }))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .px_4()
                .text_center()
                .child(
                    div()
                        .text_size(t.px(26.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child("Stacks"),
                )
                .child(
                    div()
                        .text_color(t.soft)
                        .child(tr(
                            "Your notes live in a folder of Markdown files: the vault.",
                            "Vos notes vivent dans un dossier de fichiers Markdown : le coffre.",
                        )),
                )
                .children(self.lost.as_ref().map(|gone| {
                    div()
                        .debug_selector(|| "welcome-lost".into())
                        .max_w(t.px(520.))
                        .px_3()
                        .py_2()
                        .rounded(t.large())
                        .border_1()
                        .border_color(t.border)
                        .bg(t.panel)
                        .text_size(t.font_body())
                        .child(format!("{} {}", tr("The vault was not found:", "Le coffre est introuvable :"), logic::lang::quoted(vault::shown(gone))))
                        .child(div().text_color(t.soft).child(tr(
                            "Moved, renamed, or on a disk that is not plugged in? Open it again, or start another one.",
                            "Déplacé, renommé, ou sur un disque qui n'est pas branché ? Rouvrez-le, ou commencez-en un autre.",
                        )))
                }))
                .children(self.other_vaults().into_iter().take(6).enumerate().map(|(i, known)| {
                    let path = known.path.clone();
                    div()
                        .id(("welcome-vault", i))
                        .debug_selector(move || format!("welcome-vault-{i}"))
                        .px_3()
                        .py_1()
                        .rounded(t.small())
                        .cursor_pointer()
                        .text_color(t.accent)
                        .hover(|s| s.bg(t.hover))
                        .child(format!("{} {}", tr("Open the vault", "Ouvrir le coffre"), logic::lang::quoted(known.label())))
                        .on_click(cx.listener(move |this, _, window, cx| this.switch_to(path.clone(), window, cx)))
                }))
                .children(vault::default_vault().map(|place| {
                    div()
                        .id("welcome-create")
                        .debug_selector(|| "welcome-create".into())
                        .mt_4()
                        .px_4()
                        .py_2()
                        .rounded(t.large())
                        .bg(t.accent)
                        .text_color(t.bg)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .child(format!("{} {}", tr("Start in", "Commencer dans"), vault::shown(&place)))
                        .on_click(cx.listener(move |this, _, window, cx| this.create_vault(place.clone(), window, cx)))
                }))
                .child(
                    div()
                        .id("welcome-open")
                        .px_3()
                        .py_1()
                        .rounded(t.small())
                        .cursor_pointer()
                        .text_color(t.accent)
                        .hover(|s| s.bg(t.hover))
                        .child(tr("Open another folder…", "Ouvrir un autre dossier…"))
                        .on_click(cx.listener(|this, _, window, cx| this.choose_vault(window, cx))),
                )
                .child(
                    div()
                        .id("welcome-clone")
                        .px_3()
                        .py_1()
                        .rounded(t.small())
                        .cursor_pointer()
                        .text_color(t.accent)
                        .hover(|s| s.bg(t.hover))
                        .child(tr("Clone a vault from a git address…", "Cloner un coffre depuis une adresse git…"))
                        .on_click(cx.listener(|this, _, window, cx| this.ask_clone(window, cx))),
                )
                .child(
                    div()
                        .id("welcome-join")
                        .debug_selector(|| "welcome-join".into())
                        .px_3()
                        .py_1()
                        .rounded(t.small())
                        .cursor_pointer()
                        .text_color(t.accent)
                        .hover(|s| s.bg(t.hover))
                        .child(tr("Join a vault of another device…", "Rejoindre le coffre d'un autre appareil…"))
                        .on_click(cx.listener(|this, _, window, cx| this.join_stacks(window, cx))),
                )
                .child(div().text_size(t.font_small()).text_color(t.soft).child(format!(
                    "{} · {}",
                    keys::of(cx, &OpenVault),
                    tr(
                        "a folder of Markdown notes you already have works as it is",
                        "un dossier de notes Markdown existant fonctionne tel quel",
                    )
                )))
                .children(self.palette.clone())
                .children(self.render_dialog().map(|d| d.text_left()))
    }

    pub(super) fn recalled(&self) -> std::rc::Rc<[recall::Recalled]> {
        let (day, shown) = (today(), self.indexing.shown);
        if let Some(((of, from, habits), kept)) = &*self.indexing.recalled.borrow()
            && (*of, *from) == (day, shown)
            && std::rc::Rc::ptr_eq(habits, &self.habits)
        {
            return kept.clone();
        }
        let notes: Vec<&Note> = self.notes.iter().filter(|n| !self.is_template(n) && !self.excluded(&n.path)).collect();
        let (daily, by_path) = (&self.habits.daily, self.habits.daily.by_path());
        let of_day = |date| {
            let (name, file) = (daily.name(date), self.day_file(date));
            notes.iter().copied().find(|n| if by_path { n.path == file } else { n.name == name })
        };
        let drawn: std::rc::Rc<[_]> = recall::recall(&notes, of_day, day, std::time::SystemTime::now()).into();
        *self.indexing.recalled.borrow_mut() = Some(((day, shown, self.habits.clone()), drawn.clone()));
        drawn
    }

    pub(super) fn render_empty(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme;
        let row = |id: (&'static str, usize), fill: bool| {
            div()
                .id(id)
                .debug_selector(
                    move || if id.0 == "empty-today" { id.0.to_string() } else { format!("{}-{}", id.0, id.1) },
                )
                .flex()
                .items_center()
                .gap_2()
                .rounded(t.small())
                .cursor_pointer()
                .text_color(t.soft)
                .hover(|s| if fill { s.text_color(t.text).bg(t.hover) } else { s.text_color(t.text) })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let actions: [(Box<dyn gpui::Action>, &str); 3] = [
            (Box::new(OpenPalette), "notes"),
            (Box::new(NewNote), tr("new note", "nouvelle note")),
            (Box::new(ToggleHelp), tr("shortcuts", "raccourcis")),
        ];
        let closed = self.closed();
        let keys =
            actions.into_iter().enumerate().filter(|(i, _)| !(closed && *i == 1)).filter_map(|(i, (action, what))| {
                let keys = keys::of(cx, action.as_ref());
                let cap = keycaps(&keys, t, false);
                (!keys.is_empty()).then(|| {
                    row(("empty-key", i), false)
                        .gap(t.px(6.))
                        .child(cap)
                        .child(what)
                        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
                })
            });
        let day = (self.vault.is_some() && !closed).then(|| {
            row(("empty-today", 0), false)
                .child(logo(t))
                .child(recall::long_date(today()))
                .on_click(cx.listener(|this, _, window, cx| this.open_today(window, cx)))
        });
        let recalled = if self.vault.is_some() { self.recalled() } else { [].into() };
        let again = (!recalled.is_empty()).then(|| {
            let rows = recalled.iter().cloned().enumerate().map(|(i, note)| {
                row(("empty-recall", i), true)
                    .mx(t.px(-6.))
                    .px(t.px(6.))
                    .py(t.px(2.))
                    .child(div().flex_1().min_w_0().truncate().child(note.name))
                    .child(div().flex_none().text_size(t.font_small()).child(recall::ago(note.days)))
                    .on_click(cx.listener(move |this, _, window, cx| this.open(&note.path, window, cx)))
            });
            div()
                .max_w(t.px(380.))
                .flex()
                .flex_col()
                .child(div().mb_1().text_size(t.px(11.)).text_color(t.soft).child(tr("Read again", "À relire")))
                .children(rows)
        });
        div().absolute().top(px(76.)).left_0().right_0().flex().justify_center().child(
            div()
                .w_full()
                .max_w(self.theme.page.measure(self.theme.size) + px(48.))
                .px(t.px(32.))
                .flex()
                .flex_col()
                .gap_4()
                .text_size(t.font_body())
                .children(day)
                .child(div().flex().flex_wrap().gap_x_4().gap_y_1().children(keys))
                .children(again),
        )
    }

    pub(super) fn render_pane(
        &mut self,
        pane: usize,
        group: usize,
        active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (gpui::AnyElement, Option<gpui::AnyElement>) {
        let t = self.theme;
        let said = self.pane().said.clone();
        let board = self.board_shown(cx);
        let here = self.pane().here;
        let column = (active && !said.is_empty() && !self.comments_shut)
            .then(|| {
                let panel = if self.nav.panel() == Panel::Split { self.split_width() + nav::DIVIDER } else { px(0.) };
                (self.nav.total() - self.rail_width() - panel - nav::NOTE_MIN).min(px(270.))
            })
            .filter(|width| *width >= px(140.));
        let cards =
            said.iter().filter(|_| !self.comments_shut).enumerate().map(|(i, (noted, said, at, inside, _, scope))| {
                let (at, inside) = (*at, *inside);
                let group = format!("comment-{i}");
                let words = |d: Div| {
                    d.text_color(if said.is_empty() { t.soft } else { t.text }).child(if said.is_empty() {
                        tr("(nothing written yet)", "(rien d'écrit pour l'instant)").to_string()
                    } else {
                        said.to_string()
                    })
                };
                let quote = |text: String| {
                    div()
                        .min_w_0()
                        .px_1()
                        .rounded(t.small())
                        .bg(t.hover)
                        .text_size(t.font_small())
                        .text_color(t.soft)
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(text)
                };
                div()
                    .id(("comment", i))
                    .debug_selector(|| format!("comment-{i}"))
                    .group(group.clone())
                    .px_3()
                    .py(t.px(10.))
                    .rounded(t.large())
                    .when(here == Some(i), |d| d.bg(t.bg).shadow(t.lifted()))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .cursor_pointer()
                    .when(!scope.is_empty() && !noted.is_empty(), |d| {
                        d.child(div().px_1().text_size(t.px(11.)).text_color(t.dim).child(scope.to_string()))
                    })
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_1()
                            .child(match (noted.is_empty(), scope.is_empty()) {
                                (true, false) => quote(scope.to_string()).flex_1(),
                                (true, true) => words(div().flex_1().min_w_0().px_1()),
                                (false, _) => quote(noted.to_string()).flex_1(),
                            })
                            .child(
                                ui::widgets::button(("resolve", i), "check.svg", false, t)
                                    .opacity(0.)
                                    .group_hover(group, |s| s.opacity(1.))
                                    .focus(|s| s.border_2().border_color(t.accent).opacity(1.))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.pane().editor.update(cx, |e, cx| e.resolve_comment(at, cx));
                                        window.focus(&this.pane().editor.focus_handle(cx), cx);
                                    })),
                            ),
                    )
                    .when(!noted.is_empty() || !scope.is_empty(), |d| d.child(words(div().px_1())))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pane().editor.update(cx, |e, cx| e.jump(inside, false, cx));
                        window.focus(&this.pane().editor.focus_handle(cx), cx);
                    }))
            });
        let comments = column.map(|column| {
            let title = format!("{} ({})", tr("Comments", "Commentaires"), said.len());
            let shut = ui::widgets::button("comments-shut", "close.svg", false, t)
                .debug_selector(|| "comments-shut".into())
                .tooltip(ui::widgets::tip(tr("Close", "Fermer"), String::new(), t))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.comments_shut = true;
                    cx.notify();
                }));
            div()
                .id("comments")
                .debug_selector(|| "comments".into())
                .w(column)
                .flex_none()
                .h_full()
                .pt(t.px(48.))
                .pl(nav::GAP)
                .pb_3()
                .text_size(t.font_body())
                .flex()
                .flex_col()
                .gap(nav::GAP)
                .overflow_y_scroll()
                .track_scroll(&self.comments_scroll)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px_3()
                        .child(div().flex_1().text_color(t.soft).child(title))
                        .child(shut),
                )
                .children(cards)
        });
        let note = div().flex_1().min_w_0().h_full().relative();
        let listing = match self.pane().health() {
            Some(_) => Some(self.render_health(cx)),
            None => self.pane().listing().is_some().then(|| self.render_listing(cx).into_any_element()),
        };
        let file = self.pane().file().map(|file| (file.path.clone(), file.kind.clone()));
        let tool = self.pane().tool();
        let settings = self.pane().settings();
        let note = match file {
            _ if settings => note.child(self.render_settings(window, cx)),
            _ if let Some(tool) = tool => note.flex().flex_col().child(match tool {
                nav::Mode::Graph => div().flex_1().min_h_0().child(self.graph.clone()).into_any_element(),
                _ => div().flex_1().min_h_0().pt(t.px(12.)).child(self.render_calendar(cx)).into_any_element(),
            }),
            _ if listing.is_some() => note.children(listing),
            _ if let Some(figure) = self.pane().figure().cloned() => {
                figure.update(cx, |figure, _| figure.sync(t));
                note.child(figure)
            }
            _ if board => note.child(self.render_board(cx)),
            Some((_, FileKind::Sheet(sheet))) => {
                sheet.update(cx, |sheet, _| sheet.sync(t));
                note.child(sheet)
            }
            Some((_, FileKind::List(list))) => {
                list.update(cx, |list, cx| list.sync(t, cx));
                note.child(list)
            }
            Some((_, FileKind::Drawing(canvas))) => {
                canvas.update(cx, |canvas, _| canvas.sync(t));
                note.child(canvas)
            }
            Some((_, FileKind::Svg(viewer))) => {
                viewer.update(cx, |viewer, _| viewer.sync(t));
                note.child(viewer)
            }
            Some((path, FileKind::Image)) => {
                let said = move |text: &'static str| {
                    move || {
                        div()
                            .debug_selector(|| "image-said".into())
                            .text_size(t.font_body())
                            .text_color(t.soft)
                            .child(text)
                            .into_any_element()
                    }
                };
                note.p_6().flex().items_center().justify_center().child(
                    img(path)
                        .max_w_full()
                        .max_h_full()
                        .object_fit(ObjectFit::ScaleDown)
                        .with_loading(said(tr("Loading…", "Chargement…")))
                        .with_fallback(said(tr("Unreadable image", "Image illisible"))),
                )
            }
            None => {
                let empty = self.pane().editor.read(cx).text().is_empty().then(|| self.render_empty(cx));
                note.child(self.pane().editor.clone()).children(empty)
            }
        };
        let tint = self.pane_aim.filter(|(over, _)| *over == group).map(|(_, zone)| {
            let half = gpui::relative(0.5);
            div()
                .absolute()
                .debug_selector(|| "pane-tint".into())
                .map(|d| match zone {
                    Zone::Center => d.inset_0(),
                    Zone::Edge(Side::Left) => d.top_0().bottom_0().left_0().w(half),
                    Zone::Edge(Side::Right) => d.top_0().bottom_0().right_0().w(half),
                    Zone::Edge(Side::Up) => d.left_0().right_0().top_0().h(half),
                    Zone::Edge(Side::Down) => d.left_0().right_0().bottom_0().h(half),
                })
                .bg(t.drop_tint())
                .border_1()
                .border_color(t.accent.opacity(0.5))
        });
        let area = div()
            .id(("pane", pane))
            .debug_selector(move || format!("pane-{group}"))
            .track_focus(&self.pane().zone)
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                if this.active != pane && pane < this.panes.len() {
                    this.active = pane;
                    cx.notify();
                }
            }))
            .on_drag_move(cx.listener(move |this, e: &gpui::DragMoveEvent<gpui::ExternalPaths>, _, cx| {
                let mine = matches!(&this.drop_aim, Some(DropAim { aim: Aim::Note { pane: p, .. }, .. }) if *p == pane);
                let at = e.event.position;
                match e.bounds.contains(&at).then(|| this.note_aim(pane, at, e.drag(cx).paths().len(), cx)).flatten() {
                    Some(aim) => this.aim_drop(Some(aim), cx),
                    None if mine => this.aim_drop(None, cx),
                    None => {}
                }
            }))
            .on_drop(cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                if let Some(DropAim { aim: aim @ Aim::Note { pane: p, .. }, .. }) = this.drop_aim.clone()
                    && p == pane
                {
                    this.drop_paths(paths.paths().to_vec(), aim, cx);
                }
            }))
            .on_drag_move(cx.listener(move |this, e: &gpui::DragMoveEvent<nav::Dragged>, _, cx| {
                this.aim_pane(group, None, e.bounds, e.event.position, cx)
            }))
            .on_drop(cx.listener(move |this, dragged: &nav::Dragged, window, cx| {
                if let Some(((_, zone), path)) = this.pane_aim.take().zip(dragged.paths.first().cloned()) {
                    this.drop_on_pane(group, zone, &path, window, cx);
                }
            }))
            .on_drag_move(cx.listener(move |this, e: &gpui::DragMoveEvent<tabs::TabDragged>, _, cx| {
                let tab = e.drag(cx).tab;
                this.aim_pane(group, Some(tab), e.bounds, e.event.position, cx)
            }))
            .on_drop(cx.listener(move |this, dragged: &tabs::TabDragged, window, cx| {
                if let Some((_, zone)) = this.pane_aim.take() {
                    this.drop_tab_on_pane(dragged.tab, group, zone, window, cx);
                }
            }))
            .child(note)
            .children(tint);
        (area.into_any_element(), comments.map(IntoElement::into_any_element))
    }

    fn render_layout(
        &self,
        node: &Node,
        path: &mut Vec<usize>,
        areas: &mut [Option<gpui::AnyElement>],
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let t = self.theme;
        let (axis, children) = match node {
            Node::Pane(group) => {
                return areas.get_mut(*group).and_then(Option::take).unwrap_or_else(|| div().into_any_element());
            }
            Node::Split(axis, children) => (*axis, children),
        };
        let row = axis == layout::Axis::Row;
        let mut split = div().size_full().min_w_0().min_h_0().flex().when(!row, |d| d.flex_col());
        for (at, (share, child)) in children.iter().enumerate() {
            if at > 0 {
                let (here, border) = (path.clone(), at - 1);
                let dragged = self.pane_drag.as_ref().is_some_and(|(p, b)| *p == here && *b == border);
                let id =
                    format!("pane-border-{}-{border}", here.iter().map(usize::to_string).collect::<Vec<_>>().join("."));
                let line = div()
                    .bg(if dragged { t.accent } else { gpui::transparent_black() })
                    .group_hover("pane-border", |s| s.bg(t.accent));
                split = split.child(
                    div()
                        .id(gpui::SharedString::from(id.clone()))
                        .debug_selector(move || id.clone())
                        .group("pane-border")
                        .flex_none()
                        .flex()
                        .justify_center()
                        .map(|d| match row {
                            true => d
                                .w(nav::GAP)
                                .h_full()
                                .cursor(CursorStyle::ResizeLeftRight)
                                .child(line.w(px(2.)).h_full()),
                            false => d
                                .h(nav::GAP)
                                .w_full()
                                .flex_col()
                                .cursor(CursorStyle::ResizeUpDown)
                                .child(line.h(px(2.)).w_full()),
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                match e.click_count >= 2 {
                                    true => {
                                        if let Some(node) = this.layout.at_mut(&here) {
                                            node.even();
                                        }
                                    }
                                    false => this.pane_drag = Some((here.clone(), border)),
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            path.push(at);
            let mut cell =
                div().flex_basis(px(0.)).min_w_0().min_h_0().flex().child(self.render_layout(child, path, areas, cx));
            cell.style().flex_grow = Some(*share);
            path.pop();
            split = split.child(cell);
        }
        split.into_any_element()
    }

    pub(super) fn drag_border(&mut self, path: &[usize], border: usize, at: Point<Pixels>) {
        let area = self.pane_box.get();
        let Some(Node::Split(axis, _)) = self.layout.at(path) else { return };
        let rect = self.layout.rect_of(path);
        let (from, size, min) = match axis {
            layout::Axis::Row => (area.left() + area.size.width * rect.x, area.size.width * rect.w, MIN_PANE),
            layout::Axis::Column => (area.top() + area.size.height * rect.y, area.size.height * rect.h, MIN_PANE_H),
        };
        if size <= px(0.) {
            return;
        }
        let pointer = if *axis == layout::Axis::Row { at.x } else { at.y };
        self.layout.drag(path, border, (pointer - from) / size, min / size);
    }
}
