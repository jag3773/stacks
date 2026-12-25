//! The links of the open note, in the right dock: « Linked from », the notes that lead to it with their line, and
//! « Links to », what it leads to, a note still to be written included. The index gives both (`lookups.rs`); the
//! keys are those of the panel's other lists.

use gpui::{ClickEvent, ListAlignment, ListOffset, ListState, MouseDownEvent, StyledText, list};
use logic::{lang::plural, tree::Row};

use super::{lookups::Outgoing, *};
use store::vault::stem;

/// The list on the screen: rows of one or several lines, only those in sight laid out.
pub(super) struct LinkList {
    state: ListState,
    /// The note whose links it shows.
    of: Option<PathBuf>,
}

impl Default for LinkList {
    fn default() -> Self {
        LinkList { state: ListState::new(0, ListAlignment::Top, px(200.)), of: None }
    }
}

/// An entry of the list; the numbers are those of the panel's rows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Entry {
    Nothing,
    From(usize),
    Heading,
    To(usize),
}

/// How many entries the list has for `from` notes that link here and `to` links.
fn count(from: usize, to: usize) -> usize {
    from.max(1) + if to > 0 { to + 1 } else { 0 }
}

/// What is at place `at` of the list.
fn entry(at: usize, from: usize) -> Entry {
    let first = from.max(1);
    match at {
        0 if from == 0 => Entry::Nothing,
        _ if at < first => Entry::From(at),
        _ if at == first => Entry::Heading,
        _ => Entry::To(at - first - 1 + from),
    }
}

/// The two headings of the pane.
pub(super) fn heading<E: gpui::Styled>(e: E, t: Theme) -> E {
    e.font_weight(gpui::FontWeight::SEMIBOLD).text_size(t.font_body()).text_color(t.text).pl(t.px(8.))
}

impl Shell {
    /// What the note the panel follows links to, once the index has said it.
    fn outgoing(&self) -> &[Outgoing] {
        if self.backlinks.of == *self.nav.anchor() { &self.backlinks.out } else { &[] }
    }

    /// How many rows of the panel are notes that link here; the links of the note come after.
    fn linked_from(&self) -> usize {
        self.nav.rows_of(Mode::Links).len().saturating_sub(self.outgoing().len())
    }

    /// The rows of the panel: what links here, then what this links to.
    pub(super) fn link_rows(&self) -> Vec<Row> {
        let row = |path: PathBuf, name: String| Row { path, name, depth: 0, dir: None };
        let from = self.backlinks.rows.iter().map(|(path, _)| row(path.clone(), stem(path)));
        let to = self.backlinks.out.iter().map(|link| match &link.to {
            Some(path) if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) => {
                row(path.clone(), stem(path))
            }
            Some(path) => row(path.clone(), path.file_name().unwrap_or_default().to_string_lossy().into_owned()),
            None => {
                let name = link.target.rsplit('/').next().unwrap_or(&link.target).to_string();
                row(self.vault.clone().unwrap_or_default().join(format!("{}.md", link.target)), name)
            }
        });
        from.chain(to).collect()
    }

    /// The link of the row `ix`, if nothing answers it.
    pub(super) fn missing_link(&self, ix: usize) -> Option<String> {
        let link = self.outgoing().get(ix.checked_sub(self.linked_from())?)?;
        link.to.is_none().then(|| link.target.clone())
    }

    pub(super) fn links_title(&self) -> String {
        match (self.nav.anchor(), self.linked_from()) {
            (None, _) | (_, 0) => tr("Links", "Liens").to_string(),
            (_, n) => {
                let from = plural(n, ("Linked from", "Liée depuis"), ("Linked from", "Liée depuis"));
                format!("{from} {} {}", logic::lang::number(n), plural(n, ("note", "note"), ("notes", "notes")))
            }
        }
    }

    /// The rows changed: the list measures them again, and stays where it was in the same note.
    pub(super) fn reset_links(&mut self) {
        let (from, to) = (self.linked_from(), self.outgoing().len());
        let list = &mut self.backlinks.list;
        let top = Some(list.state.logical_scroll_top()).filter(|_| list.of == *self.nav.anchor());
        list.of = self.nav.anchor().clone();
        list.state.reset(count(from, to));
        list.state.scroll_to(top.unwrap_or(ListOffset { item_ix: 0, offset_in_item: px(0.) }));
    }

    /// The row `ix` comes on screen.
    pub(super) fn reveal_link(&self, ix: usize) {
        let from = self.linked_from();
        self.backlinks.list.state.scroll_to_reveal_item(if ix < from { ix } else { ix - from + from.max(1) + 1 });
    }

    pub(super) fn render_links(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let keys = self.nav.focus().is_focused(window);
        let rows = cx.processor(move |this, at: usize, _, cx| this.render_link(at, keys, cx));
        div().flex_1().min_h_0().px_2().child(list(self.backlinks.list.state.clone(), rows).size_full())
    }

    fn render_link(&self, at: usize, keys: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        let from = self.linked_from();
        let quiet = || div().px(t.px(8.)).text_size(t.font_small()).text_color(t.soft);
        let ix = match entry(at, from) {
            Entry::Nothing => {
                return quiet()
                    .pb_2()
                    .child(tr("No note links here yet", "Aucune note ne renvoie ici pour l'instant"))
                    .into_any_element();
            }
            Entry::Heading => {
                return heading(div(), t)
                    .debug_selector(|| "links-to".into())
                    .pt(t.px(16.))
                    .pb(t.px(6.))
                    .child(tr("Links to", "Renvoie vers"))
                    .into_any_element();
            }
            Entry::From(ix) | Entry::To(ix) => ix,
        };
        let Some(row) = self.nav.rows_of(Mode::Links).get(ix) else { return div().into_any_element() };
        let missing = self.missing_link(ix).is_some();
        let selected =
            self.nav.sel().as_ref() == Some(&row.path) && (self.nav.sel_row() == ix || self.nav.mode() != Mode::Links);
        let detail = match ix < from {
            true => self.backlinks.rows.get(ix).map(|(_, line)| line.clone()).unwrap_or_default(),
            false if missing => tr("Not created yet", "Pas encore créée").to_string(),
            false => {
                let root = self.vault.as_deref().unwrap_or(Path::new(""));
                row.path.parent().map(|dir| vault::rel(root, dir)).unwrap_or_default()
            }
        };
        let selector = format!("{}-{}", if ix < from { "nav-row" } else { "link-to" }, row.name);
        let (path, there) = (row.path.clone(), !missing);
        div()
            .id(("link", ix))
            .debug_selector(move || selector.clone())
            .w_full()
            .px(t.px(8.))
            .py(t.px(7.))
            .flex()
            .flex_col()
            .gap(t.px(2.))
            .rounded(t.large())
            .cursor_pointer()
            .when(!selected, |d| d.hover(|s| s.bg(t.hover)))
            .when(selected, |d| d.bg(if keys { t.selection } else { t.selection_idle() }))
            .child(
                div()
                    .truncate()
                    .text_size(t.font_body())
                    .text_color(if missing { t.soft } else { t.text })
                    .child(row.name.clone()),
            )
            .when(!detail.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(t.font_small())
                        .text_color(if selected { t.text } else { t.soft })
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(StyledText::new(detail)),
                )
            })
            // A click opens it, with Ctrl in the pane beside, as a link of the text does with Shift.
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                this.nav.set_sel_row(ix);
                match this.nav.rows().get(ix).map(|row| row.path.clone()) {
                    Some(path) if there && e.modifiers().secondary(cx) => this.open_aside(&path, window, cx),
                    _ => this.nav_activate(ix, window, cx),
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    if there {
                        this.nav.clear_marked();
                        this.nav.set_sel(Some(path.clone()));
                        this.nav.set_sel_row(ix);
                        window.focus(this.nav.focus(), cx);
                        this.show_menu(nav::Menu::on_entry(e.position, Some(path.clone())), window, cx);
                    }
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(from: usize, to: usize) -> Vec<Entry> {
        (0..count(from, to)).map(|at| entry(at, from)).collect()
    }

    #[test]
    fn the_two_lists_follow_each_other_with_the_rows_of_the_panel() {
        assert_eq!(entries(2, 1), [Entry::From(0), Entry::From(1), Entry::Heading, Entry::To(2)]);
        assert_eq!(entries(0, 2), [Entry::Nothing, Entry::Heading, Entry::To(0), Entry::To(1)]);
        assert_eq!(entries(1, 0), [Entry::From(0)]);
    }
}
