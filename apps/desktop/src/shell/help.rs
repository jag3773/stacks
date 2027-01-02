use super::*;
use platform::config;

#[derive(Default)]
pub(super) struct Help {
    pub(super) open: bool,
    pub(super) find: Option<Entity<field::Field>>,
    pub(super) sel: Option<&'static str>,
    pub(super) edit: Option<KeyEdit>,
    pub(super) key_tap: Option<gpui::Subscription>,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) laid: std::cell::RefCell<Option<(Vec<&'static str>, gpui::Pixels)>>,
    pub(super) follow: std::rc::Rc<std::cell::Cell<bool>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum KeyIssue {
    Taken(Vec<&'static str>),
    Refused(&'static str),
}

pub(super) struct KeyEdit {
    pub(super) action: &'static str,
    pub(super) keys: String,
    pub(super) issue: Option<KeyIssue>,
}

pub(super) const KOFI: &str = "https://ko-fi.com/T6T01WC5ZC";

enum Looking {
    Sheet,
    Drawing,
    Nothing,
    NoteTable,
    Block,
}

impl Shell {
    pub(super) fn set_help(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.help.open = open;
        self.help.find = None;
        self.help.sel = None;
        self.help.edit = None;
        *self.help.laid.borrow_mut() = None;
        if open {
            let theme = self.theme;
            let find = cx.new(|cx| field::Field::new("", theme, cx));
            cx.observe(&find, |_, _, cx| cx.notify()).detach();
            cx.subscribe_in(&find, window, |this, find, event: &field::FieldEvent, window, cx| {
                if let field::FieldEvent::Done = event {
                    if let Some(action) = this.help.sel.filter(|sel| this.help_actions(cx).contains(sel)) {
                        this.key_edit(action, cx);
                    }
                } else if let field::FieldEvent::Cancel = event {
                    if find.read(cx).text().is_empty() {
                        this.set_help(false, window, cx);
                    } else {
                        find.update(cx, |find, cx| find.clear(cx));
                    }
                }
            })
            .detach();
            window.focus(&find.focus_handle(cx), cx);
            self.help.find = Some(find);
        } else if self.vault.is_none() {
            window.focus(&self.focus, cx);
        } else {
            self.focus_pane(self.active, window, cx);
        }
        cx.notify();
    }

    pub(super) fn help_actions(&self, cx: &App) -> Vec<&'static str> {
        self.help_rows(cx).into_iter().flat_map(|(_, rows)| rows).filter_map(|row| row.action).collect()
    }

    pub(super) fn help_step(&mut self, down: bool, cx: &mut Context<Self>) {
        let actions = self.help_actions(cx);
        let at = self.help.sel.and_then(|sel| actions.iter().position(|action| *action == sel));
        let next = match (at, down) {
            (None, true) => 0,
            (None, false) => actions.len().saturating_sub(1),
            (Some(at), true) => (at + 1).min(actions.len().saturating_sub(1)),
            (Some(at), false) => at.saturating_sub(1),
        };
        self.help.sel = actions.get(next).copied();
        self.help.follow.set(true);
        cx.notify();
    }

    fn keep_in_sight(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (scroll, follow, me) = (self.help.scroll.clone(), self.help.follow.clone(), cx.entity());
        let slack = self.theme.px(8.);
        gpui::canvas(
            move |row, _, cx| {
                if !follow.take() {
                    return;
                }
                let (view, offset) = (scroll.bounds(), scroll.offset());
                let (above, below) = (view.top() + slack - row.top(), row.bottom() + slack - view.bottom());
                let by = if above > px(0.) { above } else { -below.max(px(0.)) };
                if by != px(0.) {
                    scroll.set_offset(point(offset.x, (offset.y + by).min(px(0.))));
                    cx.defer(move |cx| me.update(cx, |_, cx| cx.notify()));
                }
            },
            |_, _, _, _| (),
        )
        .absolute()
        .size_full()
    }

    pub(super) fn key_edit(&mut self, action: &'static str, cx: &mut Context<Self>) {
        self.help.sel = Some(action);
        self.help.edit = Some(KeyEdit { action, keys: String::new(), issue: None });
        cx.notify();
    }

    pub(super) fn key_pressed(&mut self, stroke: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &self.help.edit else { return false };
        let (action, taken) = (edit.action, matches!(edit.issue, Some(KeyIssue::Taken(_))));
        let keys = keys::spell(stroke);
        match keys.as_str() {
            "escape" => self.help.edit = None,
            "enter" if taken => self.key_replace(cx),
            "backspace" | "delete" => self.key_set(action, String::new(), &[], cx),
            _ => {
                let open = editable();
                let others = keys::clashes(&self.bound, &defaults(), action, &keys);
                let issue = match keys::refusal(&keys) {
                    Some(keys::Why::Types) => Some(KeyIssue::Refused(tr(
                        "A key alone types text: add Ctrl, Alt or Cmd.",
                        "Une touche seule écrit du texte : ajouter Ctrl, Alt ou Cmd.",
                    ))),
                    Some(_) => Some(KeyIssue::Refused(tr(
                        "These keys cannot be a shortcut.",
                        "Ces touches ne peuvent pas servir de raccourci.",
                    ))),
                    None if others.iter().any(|other| !open.contains(other)) => Some(KeyIssue::Refused(tr(
                        "Kept for typing and moving in the text and the views.",
                        "Réservées à la saisie et au déplacement dans le texte et les vues.",
                    ))),
                    None if !others.is_empty() => Some(KeyIssue::Taken(others)),
                    None => None,
                };
                match issue {
                    None => self.key_set(action, keys, &[], cx),
                    issue => self.help.edit = Some(KeyEdit { action, keys, issue }),
                }
            }
        }
        cx.notify();
        true
    }

    pub(super) fn key_replace(&mut self, cx: &mut Context<Self>) {
        if let Some(KeyEdit { action, keys, issue: Some(KeyIssue::Taken(others)) }) = self.help.edit.take() {
            self.key_set(action, keys, &others, cx);
        }
    }

    pub(super) fn key_set(
        &mut self,
        action: &'static str,
        keys: String,
        losers: &[&'static str],
        cx: &mut Context<Self>,
    ) {
        let mut usual: Vec<String> =
            defaults().into_iter().filter(|bind| bind.action == action).map(|bind| bind.keys).collect();
        usual.dedup();
        if usual == [keys.clone()] || usual.is_empty() && keys.is_empty() {
            self.changes.remove(action);
        } else {
            self.changes.insert(action.to_string(), keys.clone());
        }
        for other in losers {
            self.changes.insert(other.to_string(), String::new());
        }
        self.help.edit = None;
        if keys::system(&keys) {
            self.say(
                Tone::Info,
                tr("The system may keep these keys for itself.", "Le système garde peut-être ces touches pour lui."),
                cx,
            );
        }
        self.rebind(cx);
        self.keep(config::File::Keys, &keys::write(&self.changes), cx);
    }

    pub(super) fn key_reset(&mut self, action: Option<&'static str>, cx: &mut Context<Self>) {
        match action {
            Some(action) => drop(self.changes.remove(action)),
            None => self.changes.clear(),
        }
        self.help.edit = None;
        self.rebind(cx);
        self.keep(config::File::Keys, &keys::write(&self.changes), cx);
    }

    pub(super) fn rebind(&mut self, cx: &mut Context<Self>) {
        let open = editable();
        let defaults = defaults();
        let mut keyless: Vec<&'static str> =
            open.iter().copied().filter(|action| !defaults.iter().any(|bind| bind.action == *action)).collect();
        keyless.sort();
        self.bound = keys::effective(&defaults, &keyless, &self.changes, &|action| open.contains(action));
        install(cx, &self.bound);
        cx.notify();
    }

    pub(super) fn help_rows(&self, cx: &App) -> keys::Sections {
        let query = self.help.find.as_ref().map(|find| find.read(cx).text().to_string()).unwrap_or_default();
        let mut sections = keys::filter(help_sections(&self.bound, &self.changes), &query);
        if let Some(at) = self.here(cx).and_then(|here| sections.iter().position(|(title, _)| *title == here)) {
            let first = sections.remove(at);
            sections.insert(0, first);
        }
        sections
    }

    fn looking_at(&self, cx: &App) -> Looking {
        if self.shown_sheet().is_some() {
            Looking::Sheet
        } else if self.pane().drawing().is_some() {
            Looking::Drawing
        } else if !self.pane().shows_note() || self.board_shown(cx) {
            Looking::Nothing
        } else if self.pane().editor.read(cx).in_table() {
            Looking::NoteTable
        } else {
            Looking::Block
        }
    }

    pub(super) fn here(&self, cx: &App) -> Option<&'static str> {
        match self.looking_at(cx) {
            Looking::Sheet => Some(tr("CSV tables", "Tableaux CSV")),
            Looking::Drawing => Some(tr("Diagrams", "Schémas")),
            Looking::NoteTable => Some(tr("Tables in a note", "Tableaux d'une note")),
            Looking::Nothing | Looking::Block => None,
        }
    }

    pub(super) fn here_group(&self, cx: &App) -> (Option<commands::Group>, &'static str) {
        use commands::Group;
        match self.looking_at(cx) {
            Looking::Sheet => (Some(Group::Table), tr("CSV table", "Tableau CSV")),
            Looking::Drawing => (Some(Group::Diagram), tr("Diagram", "Schéma")),
            Looking::Nothing => (None, ""),
            Looking::NoteTable => (Some(Group::Table), tr("Table", "Tableau")),
            Looking::Block => (Some(Group::Block), "Note"),
        }
    }

    pub(super) fn render_help(&self, short: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let rows = self.help_rows(cx);
        let none = rows.is_empty();
        let asked = self.help.find.as_ref().is_some_and(|find| !find.read(cx).text().is_empty());
        let small = |id: String, text: &'static str| {
            div()
                .id(gpui::SharedString::from(id.clone()))
                .debug_selector(move || id.clone())
                .px_1()
                .h(t.px(24.))
                .flex()
                .items_center()
                .rounded(t.small())
                .cursor_pointer()
                .text_size(t.px(11.))
                .text_color(t.soft)
                .hover(|s| s.bg(t.hover).text_color(t.text))
                .child(text)
        };
        let hint = div()
            .absolute()
            .left_0()
            .top_0()
            .text_color(t.soft)
            .child(tr("Search the shortcuts…", "Chercher un raccourci…"));
        let find = div()
            .flex_none()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .gap_2()
            .child(svg().path("search.svg").size(t.px(14.)).flex_none().text_color(t.soft))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .children(self.help.find.clone())
                    .when(!asked, |d| d.child(hint)),
            )
            .when(!self.changes.is_empty(), |d| {
                d.child(
                    small("keys-reset".into(), tr("Reset all", "Tout rétablir"))
                        .on_click(cx.listener(|this, _, _, cx| this.key_reset(None, cx))),
                )
            });
        let label = |action: &str| {
            help_sections(&[], &keys::Changes::new())
                .into_iter()
                .flat_map(|(_, rows)| rows)
                .find(|row| row.action == Some(action))
                .map_or("", |row| row.effect)
        };
        let titles: Vec<&'static str> = rows.iter().map(|(title, _)| *title).collect();
        let view = self.help.scroll.bounds();
        let lazy = !asked
            && self
                .help
                .laid
                .borrow()
                .as_ref()
                .is_some_and(|(seen, width)| *seen == titles && *width == view.size.width);
        *self.help.laid.borrow_mut() = (!asked).then(|| (titles.clone(), view.size.width));
        let margin = view.size.height / 2.;
        let contents = (!asked && !none).then(|| {
            div()
                .debug_selector(|| "help-contents".into())
                .flex_none()
                .px_5()
                .py_2()
                .border_b_1()
                .border_color(t.border)
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x_1()
                .text_size(t.font_small())
                .children(titles.into_iter().enumerate().map(|(i, title)| {
                    small(format!("help-to-{i}"), title).text_color(t.accent).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.help.scroll.scroll_to_item(i);
                            *this.help.laid.borrow_mut() = None;
                            cx.notify();
                        },
                    ))
                }))
                .child(div().flex_1().min_w(t.px(200.)).text_right().text_color(t.soft).child(tr(
                    "Click the keys of a line to change them",
                    "Cliquez les touches d'une ligne pour les changer",
                )))
        });
        let sections = rows.into_iter().enumerate().map(|(i, (title, rows))| {
            let busy = rows.iter().any(|row| {
                row.action.is_some()
                    && (row.action == self.help.sel
                        || self.help.edit.as_ref().is_some_and(|edit| Some(edit.action) == row.action))
            });
            let shift = self.help.scroll.offset().y;
            if let Some(far) = self.help.scroll.bounds_for_item(i).filter(|at| {
                lazy && !busy
                    && (at.bottom() + shift < view.top() - margin || at.top() + shift > view.bottom() + margin)
            }) {
                return div().w(t.px(370.)).max_w_full().h(far.size.height);
            }
            div()
                .w(t.px(370.))
                .max_w_full()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().mb_1().text_color(t.accent).text_size(t.font_small()).child(title))
                .children(rows.into_iter().map(|row| {
                    let edit = self.help.edit.as_ref().filter(|edit| Some(edit.action) == row.action);
                    let chosen = row.action.is_some() && row.action == self.help.sel;
                    let keys = match row.action {
                        None if row.keys.contains(' ') => div()
                            .w(t.px(156.))
                            .flex_none()
                            .font_family(t.mono)
                            .text_size(t.font_small())
                            .child(row.keys.clone()),
                        None => div().w(t.px(156.)).flex_none().child(keycaps(&row.keys, t, false).flex_wrap()),
                        Some(action) => {
                            let color = if edit.is_some() || row.changed { t.accent } else { t.text };
                            let shown = if edit.is_some() {
                                div()
                                    .font_family(t.mono)
                                    .text_size(t.font_small())
                                    .child(tr("Press the keys…", "Tapez les touches…"))
                            } else if row.keys.is_empty() {
                                div().font_family(t.mono).text_size(t.font_small()).child("—")
                            } else {
                                keycaps(&row.keys, t, false).flex_wrap()
                            };
                            let key = div()
                                .id(gpui::SharedString::from(format!("key-{action}")))
                                .debug_selector(move || format!("key-{action}"))
                                .px_1()
                                .rounded(t.small())
                                .bg(t.border.opacity(0.6))
                                .cursor_pointer()
                                .text_color(color)
                                .hover(|s| s.bg(t.hover))
                                .child(shown)
                                .on_click(cx.listener(move |this, _, _, cx| this.key_edit(action, cx)));
                            let reset = small(format!("key-reset-{action}"), tr("default", "défaut"))
                                .on_click(cx.listener(move |this, _, _, cx| this.key_reset(Some(action), cx)));
                            div()
                                .debug_selector(move || format!("key-column-{action}"))
                                .w(t.px(156.))
                                .flex_none()
                                .flex()
                                .flex_wrap()
                                .items_start()
                                .gap_1()
                                .child(key)
                                .when(row.changed && edit.is_none(), |d| d.child(reset))
                        }
                    };
                    let note = edit.map(|edit| match &edit.issue {
                        None => div().text_size(t.font_small()).text_color(t.soft).child(tr(
                            "Backspace: no shortcut · Esc: cancel",
                            "Retour arrière : aucun raccourci · Échap : annuler",
                        )),
                        Some(KeyIssue::Refused(why)) => {
                            div().text_size(t.font_small()).child(logic::lang::colon(keys::show(&edit.keys), why))
                        }
                        Some(KeyIssue::Taken(others)) => div()
                            .text_size(t.font_small())
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .child(div().w_full().child(logic::lang::colon(
                                keys::show(&edit.keys),
                                format!(
                                    "{} {}",
                                    tr("already used by:", "déjà utilisé par :"),
                                    others.iter().map(|other| label(other)).collect::<Vec<_>>().join(", ")
                                ),
                            )))
                            .child(
                                small("key-replace".into(), tr("Replace (Enter)", "Remplacer (Entrée)"))
                                    .text_color(t.text)
                                    .on_click(cx.listener(|this, _, _, cx| this.key_replace(cx))),
                            )
                            .child(small("key-keep".into(), tr("Cancel (Esc)", "Annuler (Échap)")).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.help.edit = None;
                                    cx.notify();
                                }),
                            )),
                    });
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .rounded(t.small())
                        .when(chosen, |d| d.relative().bg(t.selection_idle()).child(self.keep_in_sight(cx)))
                        .child(div().flex().gap_3().child(keys).child(
                            div().flex_1().min_w_0().text_color(if chosen { t.text } else { t.soft }).child(row.effect),
                        ))
                        .children(note)
                }))
        });
        let link = |id: &'static str, icon: &'static str, label: &'static str, url: &'static str| {
            div()
                .id(id)
                .px_2()
                .py_1()
                .flex()
                .items_center()
                .gap_1p5()
                .rounded(t.small())
                .cursor_pointer()
                .text_color(t.accent)
                .hover(|s| s.bg(t.hover))
                .child(svg().path(icon).size(t.px(14.)).flex_none().text_color(t.accent))
                .child(label)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| cx.open_url(url))
        };
        let about = div()
            .flex_none()
            .map(|d| if short { d.w_full().pt_3() } else { d.px_5().py_3() })
            .border_t_1()
            .border_color(t.border)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(logo(t))
            .child(format!("Stacks {}", env!("CARGO_PKG_VERSION")))
            .child(div().flex_1().min_w(t.px(200.)).text_color(t.soft).child(tr(
                "Research library and Markdown notes app, in plain files you own.",
                "Bibliothèque de recherche et notes Markdown, dans de simples fichiers qui vous appartiennent.",
            )))
            .child(link("about-github", "code.svg", "GitHub", env!("CARGO_PKG_REPOSITORY")))
            .child(link("about-kofi", "heart.svg", tr("Support on Ko-fi", "Soutenir sur Ko-fi"), KOFI));
        let (inside, below) = if short { (Some(about), None) } else { (None, Some(about)) };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .p_4()
            .flex()
            .items_start()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.set_help(false, window, cx)))
            .child(
                crate::ui::widgets::floating(t)
                    .id("help")
                    .w(t.px(812.))
                    .max_w_full()
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .text_size(t.font_body())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_action(cx.listener(|this, _: &palette::Prev, _, cx| this.help_step(false, cx)))
                    .on_action(cx.listener(|this, _: &palette::Next, _, cx| this.help_step(true, cx)))
                    .child(find)
                    .children(contents)
                    .child(
                        div()
                            .id("help-keys")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.help.scroll)
                            .p_5()
                            .flex()
                            .flex_wrap()
                            .gap_x_6()
                            .gap_y_4()
                            .children(sections)
                            .when(none, |d| {
                                d.child(
                                    div()
                                        .text_color(t.soft)
                                        .child(tr("No shortcut matches.", "Aucun raccourci ne correspond.")),
                                )
                            })
                            .children(inside),
                    )
                    .children(below)
                    .with_animation(
                        "help-in",
                        Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                        |help, delta| help.opacity(delta),
                    ),
            )
    }
}
