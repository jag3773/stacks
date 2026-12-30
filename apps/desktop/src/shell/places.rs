//! The side panel open beside the note: one column on the ground, headed by the app's mark, with
//! the field that finds or runs anything, the places of the vault, then the tools of the left dock
//! (the tree at first) and a strip for the rest. Folded, on the whole window or with the graph
//! alone, the panel is the icon rail of `rail.rs`.

use gpui::{Action, ClickEvent, Context, Div, MouseDownEvent, Pixels, Stateful, Window, div, prelude::*, svg};
use logic::lang::{number, tr};

use super::*;
use crate::actions::{ShowInbox, ShowLibrary};
use crate::ui::widgets::tip;
use crate::views::nav::*;

/// Height of a place's row and of the column's head, at scale 1.
const PLACE: f32 = 32.;
const HEAD: f32 = 44.;

/// One place of the vault: its row in the column.
struct PlaceRow {
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    keys: String,
    /// How many things it holds, once the index has read them.
    count: Option<usize>,
    /// What the window shows.
    on: bool,
    go: Go,
}

/// Where a place leads.
#[derive(Clone, Copy)]
enum Go {
    /// A dock tool, that Shift+click stacks with the others.
    Tool(Mode),
    Library,
    Inbox,
}

impl Shell {
    /// The left dock is drawn as the open column: beside the note, with a tool that is a list.
    pub(super) fn column(&self) -> bool {
        self.left_open() && self.nav.panel() == Panel::Split && self.nav.width_mode() != Mode::Graph
    }

    /// Width of the icon rail; none when the open column holds its buttons.
    pub(super) fn rail_width(&self) -> Pixels {
        if self.column() { px(0.) } else { self.theme.px(RAIL) }
    }

    /// Shows the panel, or folds it onto its rail.
    pub(super) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.left_open() {
            self.nav.set_panel(Panel::Rail);
        } else {
            self.nav.set_panel(Panel::Split);
            // Its last tool went to a tab: it opens on another one, not on nothing.
            let tabs = self.tabbed();
            if self.dock_tools(false).is_empty()
                && let Some(other) = Mode::ALL.into_iter().find(|m| !self.nav.right().contains(m) && !tabs.contains(m))
            {
                self.put_tool(other);
            }
            self.refresh_graph(cx);
        }
        self.settle_nav(window, cx);
    }

    /// A place's row was clicked. The graph needs room: it opens as a tab. The others show in the
    /// panel, and stay there when they are asked for again.
    fn go_to_place(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if mode == Mode::Graph {
            return self.tool_to_tab(mode, window, cx);
        }
        // The notes asked for from a page that is none: the last one read comes back with the tree.
        if mode == Mode::Tree && (self.pane().tool() == Some(Mode::Graph) || self.library_in_sight()) {
            self.back_to_notes(window, cx);
        }
        if self.dock_tools(false).contains(&mode) {
            self.nav.activate(mode);
            return window.focus(self.nav.focus(), cx);
        }
        self.show_nav(mode, false, window, cx);
    }

    /// Brings back the tab of the note read last, or opens it; an empty note when the vault has none.
    fn back_to_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab =
            |path: &Path| self.panes.iter().position(|pane| pane.shows_note() && pane.path.as_deref() == Some(path));
        if let Some(tab) = self.recent.iter().find_map(|path| tab(path)) {
            return self.focus_pane(tab, window, cx);
        }
        match self.by_recency().first().map(|note| note.path.clone()) {
            Some(path) => self.open(&path, window, cx),
            None => {
                self.fresh_tab(window, cx);
                self.focus_pane(self.active, window, cx);
            }
        }
    }

    /// The place of the panel that is lit. Only one is: none here when the page is a place itself, the graph or the
    /// library's list; of the notes and the calendar stacked, the one that has the keys.
    pub(super) fn tool_lit(&self) -> Option<Mode> {
        if self.pane().tool() == Some(Mode::Graph) || self.library_in_sight() {
            return None;
        }
        [self.nav.mode(), Mode::Tree, Mode::Calendar]
            .into_iter()
            .find(|mode| matches!(mode, Mode::Tree | Mode::Calendar) && self.tool_shown(*mode))
    }

    fn places(&self, cx: &mut Context<Self>) -> Vec<PlaceRow> {
        let keys = |action: &dyn Action| crate::ui::keys::of(cx, action);
        let graph = self.pane().tool() == Some(Mode::Graph);
        let library = self.library_in_sight();
        let lit = |mode| self.tool_lit() == Some(mode);
        let read = !self.scanning && self.unreadable.iter().all(|(dir, _)| Some(dir) != self.vault.as_ref());
        vec![
            PlaceRow {
                id: "nav-library",
                icon: "i-book.svg",
                label: tr("Library", "Bibliothèque"),
                keys: keys(&ShowLibrary),
                count: self.library.counts.sources,
                on: library,
                go: Go::Library,
            },
            PlaceRow {
                id: "nav-inbox",
                icon: "i-inbox.svg",
                label: tr("Inbox", "Boîte de réception"),
                keys: keys(&ShowInbox),
                count: self.library.counts.inbox,
                on: false,
                go: Go::Inbox,
            },
            PlaceRow {
                id: "nav-tree",
                icon: "file.svg",
                label: "Notes",
                keys: keys(&ShowTree),
                count: read.then_some(self.notes.len()),
                on: lit(Mode::Tree),
                go: Go::Tool(Mode::Tree),
            },
            PlaceRow {
                id: "nav-calendar",
                icon: "i-calendar.svg",
                label: tr("Calendar", "Calendrier"),
                keys: keys(&ShowCalendar),
                count: None,
                on: lit(Mode::Calendar),
                go: Go::Tool(Mode::Calendar),
            },
            PlaceRow {
                id: "nav-graph",
                icon: "graph.svg",
                label: tr("Graph", "Graphe"),
                keys: String::new(),
                count: None,
                on: graph,
                go: Go::Tool(Mode::Graph),
            },
        ]
    }

    fn render_place(&self, place: PlaceRow, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let PlaceRow { id, icon, label, keys, count, on, go } = place;
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .flex_none()
            .h(t.px(PLACE))
            .px(t.px(10.))
            .flex()
            .items_center()
            .gap(t.px(10.))
            .rounded(t.tab())
            .cursor_pointer()
            .text_size(t.font_body())
            .text_color(if on { t.text } else { t.soft })
            .tab_index(0)
            .key_context(crate::ui::keys::context::BUTTON)
            .focus(|s| s.border_2().border_color(t.accent))
            .when(on, |d| d.bg(t.hover).font_weight(gpui::FontWeight::SEMIBOLD))
            .hover(|s| s.bg(t.hover))
            .active(|s| s.bg(t.pressed))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(svg().path(icon).size(t.px(16.)).flex_none().text_color(if on { t.signal } else { t.soft }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(count.filter(|n| *n > 0).map(|n| {
                div()
                    .debug_selector(move || format!("{id}-count"))
                    .flex_none()
                    .font_family(t.mono)
                    .font_weight(gpui::FontWeight::NORMAL)
                    .text_size(t.font_small())
                    .text_color(t.soft)
                    .child(number(n))
            }))
            .when(!keys.is_empty(), |d| d.tooltip(tip(label, keys, t)))
            // Shift+click: with the others of its dock, one above the other.
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| match go {
                Go::Tool(mode) if e.modifiers().shift => this.stack_tool(mode, window, cx),
                Go::Tool(mode) => this.go_to_place(mode, window, cx),
                Go::Library => this.show_library(window, cx),
                Go::Inbox => this.show_inbox(window, cx),
            }))
    }

    /// The column: head, field, places, the dock's tools, and the strip of what has no row.
    pub(super) fn render_column(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let palette = crate::ui::keys::of(cx, &crate::actions::OpenPalette);
        let head = div()
            .flex_none()
            .h(t.px(HEAD))
            .pl(t.px(10.))
            .pr(t.px(4.))
            .flex()
            .items_center()
            .overflow_hidden()
            .child(self.commands_button(true, cx))
            .child(
                div()
                    .debug_selector(|| "rail-free".into())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(!self.nav.native_bar(), |d| d.map(crate::ui::widgets::drag_window))
                    .child(self.vault_band(cx)),
            )
            .child(self.travel_button(false, cx))
            .child(self.travel_button(true, cx))
            .child(
                crate::ui::widgets::button("nav-hide", "panel.svg", false, t)
                    .debug_selector(|| "nav-hide".into())
                    .tooltip(tip(
                        tr("Hide the panel", "Masquer le panneau"),
                        crate::ui::keys::of(cx, &crate::actions::TogglePanel),
                        t,
                    ))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_panel(window, cx))),
            );
        let field = div()
            .id("nav-search")
            .debug_selector(|| "nav-search".into())
            .flex_none()
            .h(t.px(34.))
            .mb(t.px(12.))
            .px(t.px(10.))
            .flex()
            .items_center()
            .gap(t.px(8.))
            .rounded(t.large())
            .border_1()
            .border_color(t.border)
            .bg(t.bg)
            .cursor_pointer()
            .tab_index(0)
            .key_context(crate::ui::keys::context::BUTTON)
            .focus(|s| s.border_color(t.accent))
            .hover(|s| s.border_color(t.dim))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .text_size(t.font_body())
            .text_color(t.soft)
            .child(svg().path("search.svg").size(t.px(16.)).flex_none().text_color(t.soft))
            .child(div().flex_1().min_w_0().truncate().child(tr("Find or run anything", "Chercher ou lancer")))
            .child(div().flex_none().font_family(t.mono).text_size(t.px(11.)).child(palette))
            .on_click(cx.listener(|this, _, window, cx| this.show_palette("", window, cx)));
        let places = self.places(cx).into_iter().map(|place| self.render_place(place, cx)).collect::<Vec<_>>();
        let strip = div()
            .debug_selector(|| "nav-strip".into())
            .flex_none()
            // Eight buttons, those of a vault that syncs, stand in one row of the panel's own width.
            .px(t.px(4.))
            .pt_1()
            .flex()
            .flex_wrap()
            .children(self.strip_buttons(cx));
        div()
            .debug_selector(|| "nav-column".into())
            .flex_none()
            .w(self.split_width())
            .h_full()
            .flex()
            .flex_col()
            .child(head)
            // A short window: the places scroll, the tools keep a few rows.
            .child(
                div()
                    .id("nav-places")
                    .min_h_0()
                    .px_2()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(t.px(2.))
                    .child(field)
                    .children(places),
            )
            .child(self.render_stack(false, window, cx).flex_1().min_h(t.px(96.)).mt(t.px(12.)))
            .child(strip)
    }

    /// The handle between the panel and the note, invisible until the pointer is over it;
    /// double-click: original width.
    pub(super) fn nav_divider(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        div()
            .id("nav-divider")
            .debug_selector(|| "nav-divider".into())
            .flex_none()
            .w(DIVIDER)
            .h_full()
            .flex()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .group("nav-divider")
            .child(
                div()
                    .w_full()
                    .h_full()
                    .when(self.nav.dragging(), |d| d.bg(t.hover))
                    .group_hover("nav-divider", |s| s.bg(t.hover)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    if e.click_count >= 2 {
                        *this.nav.width() = if this.nav.width_mode() == Mode::Graph { px(0.) } else { LIST_W };
                        this.nav.set_panel(Panel::Split);
                        this.settle_nav(window, cx);
                    } else {
                        this.nav.set_dragging(true);
                    }
                    cx.stop_propagation();
                }),
            )
    }
}
