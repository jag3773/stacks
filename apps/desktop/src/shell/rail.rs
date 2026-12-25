//! The icon rail, the folded form of the side panel, and its buttons, which the open column
//! (`places.rs`) shares; then the left dock beside it with the border that sizes it.

use gpui::{
    Action, AnyElement, ClickEvent, Context, CursorStyle, Div, MouseButton, MouseDownEvent, Stateful, Window, div,
    prelude::*, px, svg,
};
use logic::lang::tr;

use super::*;
use crate::ui::widgets::{button, tip, title_text};
use crate::views::nav::*;

impl Shell {
    /// The app's mark, and its name when there is room for it: the commands, on every system.
    pub(super) fn commands_button(&self, named: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let keys = crate::ui::keys::of(cx, &crate::actions::ToggleCommands);
        div()
            .id("nav-commands")
            .debug_selector(|| "nav-commands".into())
            .h(t.px(28.))
            .min_w(t.px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .when(named, |d| d.px(t.px(8.)).gap(t.px(9.)))
            .rounded(t.small())
            .cursor_pointer()
            .tab_index(0)
            .focus(|s| s.border_2().border_color(t.accent))
            .hover(|s| s.bg(t.hover))
            .active(|s| s.bg(t.pressed))
            .child(div().debug_selector(|| "rail-logo".into()).child(crate::ui::assets::logo(t)))
            .when(named, |d| d.child(title_text(div(), t, 17.).child("Stacks")))
            .tooltip(tip(tr("Commands", "Commandes"), keys, t))
            .on_click(cx.listener(|this, _, window, cx| this.open_commands(window, cx)))
    }

    /// Back, or `forward`, in what was shown.
    pub(super) fn travel_button(&self, forward: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let (id, icon, on, label, keys) = match forward {
            false => (
                "nav-back",
                "chevron-left.svg",
                self.history.can_back(),
                tr("Back", "Précédent"),
                crate::ui::keys::of(cx, &crate::actions::GoBack),
            ),
            true => (
                "nav-forward",
                "chevron-right.svg",
                self.history.can_forward(),
                tr("Forward", "Suivant"),
                crate::ui::keys::of(cx, &crate::actions::GoForward),
            ),
        };
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .w(t.px(28.))
            .h(t.px(24.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(t.small())
            .when(on, |d| d.cursor_pointer().hover(|s| s.bg(t.hover)).active(|s| s.bg(t.pressed)))
            .child(svg().path(icon).size(t.px(14.)).flex_none().text_color(if on { t.soft } else { t.dim }))
            .tooltip(tip(label, keys, t))
            .on_click(cx.listener(move |this, _, window, cx| this.travel(forward, window, cx)))
    }

    /// The button of a dock tool: the one in sight is a small sheet laid on the ground.
    fn tool_button(&self, mode: Mode, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let keys = |action: &dyn Action| crate::ui::keys::of(cx, action);
        let (id, icon, label, keys) = match mode {
            Mode::Tree => ("nav-tree", "tree.svg", tr("Vault tree", "Arbre du coffre"), keys(&ShowTree)),
            Mode::Recent => ("nav-recent", "clock.svg", tr("Recent notes", "Notes récentes"), keys(&ShowRecent)),
            Mode::Graph => ("nav-graph", "graph.svg", tr("Graph of the notes", "Graphe des notes"), keys(&ShowGraph)),
            Mode::Tags => ("nav-tags", "tag.svg", "Tags", keys(&ShowTags)),
            Mode::Links => ("nav-links", "backlink.svg", tr("Backlinks", "Rétroliens"), keys(&ShowLinks)),
            Mode::Calendar => ("nav-calendar", "i-calendar.svg", tr("Calendar", "Calendrier"), keys(&ShowCalendar)),
            Mode::Search => (
                "nav-find",
                "find-text.svg",
                tr("Search the text of the vault", "Chercher dans le texte du coffre"),
                keys(&crate::actions::SearchVault),
            ),
        };
        let on = self.tool_shown(mode);
        button(id, icon, on, t)
            .rounded(t.large())
            .when(on, |d| d.bg(t.bg).shadow(t.lifted()))
            .debug_selector(move || id.to_string())
            .tooltip(tip(label, keys, t))
            // Shift+click: with the others of its dock, one above the other.
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| match (e.modifiers().shift, mode) {
                (_, Mode::Search) if !this.tool_shown(Mode::Search) => this.open_vault_find(window, cx),
                (true, m) if m != Mode::Search => this.stack_tool(m, window, cx),
                _ => this.show_nav(mode, true, window, cx),
            }))
    }

    fn new_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        button("nav-new", "plus.svg", false, t)
            .debug_selector(|| "nav-new".into())
            .tooltip(tip(tr("New note", "Nouvelle note"), crate::ui::keys::of(cx, &crate::actions::NewNote), t))
            .on_click(cx.listener(|this, _, window, cx| this.new_note_here(window, cx)))
    }

    /// The vault's trash (what it holds, to take it back), its sync if it is kept in git (turning
    /// while it runs, with a mark when the last one failed), and the settings.
    fn vault_buttons(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let t = self.theme;
        let mut buttons = vec![
            button("nav-trash", "trash.svg", false, t)
                .debug_selector(|| "nav-trash".into())
                .tooltip(tip(tr("Trash: restore a note", "Corbeille : restaurer une note"), String::new(), t))
                .on_click(cx.listener(|this, _, window, cx| this.open_trash(window, cx))),
        ];
        if self.vault.as_ref().is_some_and(|root| root.join(".git").exists()) {
            let (busy, broken) = (self.syncing, self.sync_broken);
            let said = if broken {
                tr(
                    "Sync the vault (the last sync failed)",
                    "Synchroniser le coffre (la dernière synchronisation a échoué)",
                )
            } else {
                tr("Sync the vault with git", "Synchroniser le coffre par git")
            };
            buttons.push(
                button("nav-sync", if busy { "spinner.svg" } else { "sync.svg" }, busy, t)
                    .debug_selector(|| "nav-sync".into())
                    .relative()
                    .tooltip(tip(said, crate::ui::keys::of(cx, &crate::actions::SyncVault), t))
                    .on_click(cx.listener(|this, _, window, cx| this.git_sync(window, cx)))
                    .when(broken && !busy, |d| {
                        d.child(
                            div()
                                .debug_selector(|| "nav-sync-broken".into())
                                .absolute()
                                .top(t.px(3.))
                                .right(t.px(3.))
                                .size(t.px(7.))
                                .rounded_full()
                                .bg(t.hue(crate::ui::theme::RED, t.panel)),
                        )
                    }),
            );
        }
        buttons.push(
            button("nav-settings", "gear.svg", self.pane().settings(), t)
                .debug_selector(|| "nav-settings".into())
                .tooltip(tip(tr("Settings", "Réglages"), crate::ui::keys::of(cx, &crate::actions::OpenSettings), t))
                .on_click(cx.listener(|this, _, window, cx| this.open_settings(None, window, cx))),
        );
        buttons
    }

    /// What the open column gives no row: the other tools of the dock, a new note, the vault's buttons.
    pub(super) fn strip_buttons(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let mut buttons = vec![self.new_button(cx)];
        for mode in [Mode::Recent, Mode::Tags, Mode::Links, Mode::Search] {
            buttons.push(self.tool_button(mode, cx));
        }
        buttons.extend(self.vault_buttons(cx));
        buttons
    }

    fn render_rail(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let group = || div().mt(t.px(28.)).flex().flex_col().items_center();
        div()
            .id("rail")
            .flex_none()
            .w(t.px(RAIL))
            .h_full()
            // A short window: the rail scrolls, its last buttons stay reachable.
            .overflow_y_scroll()
            .py_2()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            // The open vault's colour, if it has one: always in sight, so as to know where one writes.
            .child(self.vault_band(cx))
            .child(self.commands_button(false, cx))
            // Three groups, one button's height apart: navigation, the panel's views, actions.
            .child(group().child(self.travel_button(false, cx)).child(self.travel_button(true, cx)))
            .child(group().gap_1().children(Mode::ALL.map(|mode| self.tool_button(mode, cx))))
            .child(
                group()
                    .gap_1()
                    .child(
                        button("nav-search", "search.svg", false, t)
                            .debug_selector(|| "nav-search".into())
                            .tooltip(tip(
                                tr("Find or create a note", "Chercher ou créer une note"),
                                crate::ui::keys::of(cx, &crate::actions::OpenPalette),
                                t,
                            ))
                            .on_click(cx.listener(|this, _, window, cx| this.show_palette("", window, cx))),
                    )
                    .child(self.new_button(cx)),
            )
            .child(
                div()
                    .debug_selector(|| "rail-free".into())
                    .flex_1()
                    .w_full()
                    .when(!self.nav.native_bar(), |d| d.map(crate::ui::widgets::drag_window)),
            )
            .children(self.vault_buttons(cx))
    }

    /// The left side of the window: the open column, or the rail and the left dock if it is open;
    /// then the border that sizes the panel.
    pub(super) fn render_nav(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let wrapper = div().h_full().flex().min_w_0();
        if self.column() {
            let column = self.render_column(window, cx);
            return wrapper
                .flex_none()
                .child(crate::ui::widgets::fade_in(column, "nav-in", &t))
                .child(self.nav_divider(cx))
                .into_any_element();
        }
        let unfolded = self.left_open();
        // A header dragged from the right dock: the rail of a folded panel takes it.
        let rail = self
            .render_rail(cx)
            .on_drag_move(cx.listener(|this, e: &gpui::DragMoveEvent<docks::ToolDragged>, _, cx| {
                this.tool_drag = true;
                if !this.left_open() {
                    let inside = e.bounds.contains(&e.event.position);
                    match inside {
                        true => this.aim_tool(Some((false, 0)), cx),
                        false if this.tool_aim == Some((false, 0)) => this.aim_tool(None, cx),
                        false => {}
                    }
                }
            }))
            .when(!unfolded, |d| {
                d.on_drop(cx.listener(|this, dragged: &docks::ToolDragged, window, cx| {
                    if this.tool_aim.take() == Some((false, 0)) {
                        this.place_tool(dragged.mode, false, 0, window, cx);
                    }
                }))
                .when(self.tool_aim == Some((false, 0)), |d| d.bg(t.drop_tint()))
            });
        if !unfolded {
            return wrapper.flex_none().child(rail).into_any_element();
        }
        let content = self.render_stack(false, window, cx);
        wrapper
            .map(|d| if self.nav.panel() == Panel::Full { d.flex_1() } else { d.flex_none() })
            .child(rail)
            .child(crate::ui::widgets::fade_in(content, "nav-in", &t))
            .child(self.nav_divider(cx))
            .into_any_element()
    }

    /// The handle between the panel and the note, invisible until the pointer is over it;
    /// double-click: original width.
    fn nav_divider(&self, cx: &mut Context<Self>) -> Stateful<Div> {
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
