use super::*;
use crate::views::nav::DIVIDER;

const NOTE_ROOM: Pixels = px(440.);

pub(super) type ToolAim = (bool, usize);

#[derive(Clone)]
pub(super) struct ToolDragged {
    pub mode: Mode,
    pub name: String,
    pub theme: Theme,
}

impl Render for ToolDragged {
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
    pub(super) fn tool_tab(&self, mode: Mode) -> Option<usize> {
        self.panes.iter().position(|pane| pane.tool() == Some(mode))
    }

    pub(super) fn tabbed(&self) -> Vec<Mode> {
        self.panes.iter().filter_map(|pane| pane.tool()).collect()
    }

    pub(super) fn dock_tools(&self, right: bool) -> Vec<Mode> {
        self.nav.dock_tools(right, &self.tabbed())
    }

    pub(super) fn left_open(&self) -> bool {
        self.nav.left_open(&self.tabbed())
    }

    pub(super) fn right_open(&self) -> bool {
        self.nav.right_open(&self.tabbed())
    }

    pub(super) fn tool_shown(&self, mode: Mode) -> bool {
        self.tool_tab(mode).is_some() || self.docked_now(mode)
    }

    pub(super) fn put_tool(&mut self, mode: Mode) {
        let tabs = self.tabbed();
        self.nav.put_tool(mode, &tabs);
    }

    pub(super) fn seat_tool(&mut self, mode: Mode) {
        if self.nav.right().contains(&mode) && self.right_open() && self.right_width() <= px(0.) {
            let tabs = self.tabbed();
            self.nav.place_tool(mode, false, self.dock_tools(false).len(), &tabs);
        }
    }

    pub(super) fn stack_tool(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = self.tabbed();
        if tabs.contains(&mode) {
            return self.show_nav(mode, false, window, cx);
        }
        match self.docked_now(mode) {
            true => self.hide_tool(mode, window, cx),
            false => {
                self.nav.stack_tool(mode, &tabs);
                self.seat_tool(mode);
                window.focus(self.nav.focus(), cx);
                self.refresh_graph(cx);
                self.settle_nav(window, cx);
            }
        }
    }

    pub(super) fn hide_tool(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = self.tabbed();
        let right = self.nav.right().contains(&mode);
        let had_focus = self.nav.focus().contains_focused(window, cx);
        self.nav.hide_tool(mode, &tabs);
        match self.nav.next_docked(right, &tabs) {
            Some(next) if had_focus => self.nav.activate(next),
            _ if had_focus => self.focus_pane(self.active, window, cx),
            _ => {}
        }
        self.settle_nav(window, cx);
    }

    pub(super) fn fold_tool(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.nav.toggle_fold(mode);
        self.nav.save();
        cx.notify();
    }

    pub(super) fn right_width(&self) -> Pixels {
        let left =
            if self.left_open() && self.nav.panel() == Panel::Split { self.split_width() + DIVIDER } else { px(0.) };
        let room = self.nav.total() - self.rail_width() - left - self.nav.aside() - DIVIDER - NOTE_ROOM;
        match room < px(160.) {
            true => px(0.),
            false => self.nav.right_w().clamp(px(160.), room),
        }
    }

    pub(super) fn drag_right(&mut self, x: Pixels, cx: &mut Context<Self>) {
        self.nav.drag_right(x);
        cx.notify();
    }

    pub(super) fn move_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.nav.mode();
        let right = !self.nav.right().contains(&mode);
        let at = self.dock_tools(right).len();
        self.place_tool(mode, right, at, window, cx);
    }

    pub(super) fn place_tool(
        &mut self,
        mode: Mode,
        right: bool,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tabs = self.tabbed();
        self.nav.place_tool(mode, right, at, &tabs);
        window.focus(self.nav.focus(), cx);
        self.refresh_graph(cx);
        self.settle_nav(window, cx);
    }

    pub(super) fn aim_tool(&mut self, aim: Option<ToolAim>, cx: &mut Context<Self>) {
        if aim != self.tool_aim {
            self.tool_aim = aim;
            cx.notify();
        }
    }

    pub(super) fn tool_as_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = Some(self.nav.mode()).filter(|m| m.tabs()).unwrap_or(Mode::Graph);
        self.tool_to_tab(mode, window, cx);
    }

    pub(super) fn tool_to_tab(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.nav.give_note_room();
        if self.tool_tab(mode).is_none() {
            self.fresh_tab(window, cx);
            self.pane_mut().set_tool(mode);
            self.refresh_graph(cx);
        }
        let tab = self.tool_tab(mode).unwrap_or(self.active);
        self.focus_pane(tab, window, cx);
        self.settle_nav(window, cx);
    }
}
