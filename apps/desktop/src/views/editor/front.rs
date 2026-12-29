//! The front matter in the note: a card of its properties (`views::properties`) in place of its lines, their text
//! when the caret is in them or when it was asked for, and what is wrong when they cannot be read.
//!
//! The card is not one of the editor's children: it has the keys to itself. It lies in a room the layout keeps for
//! it, under the title or above the first line, at its own height, measured before the text is laid out.

use super::{cursor::Motion, *};
use crate::views::properties::{PropertyCard, Rows};
use gpui::Subscription;

/// What stands for the front matter.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Shown {
    /// Its lines, or nothing if the note has none.
    #[default]
    Text,
    /// The card, its lines out of sight.
    Card,
    /// Its lines, and above them what is wrong with them.
    Problem,
}

/// Where the note is and the names its properties can take: given by the shell, a note shown elsewhere has none.
#[derive(Clone)]
pub struct Place {
    pub path: gpui::SharedString,
    pub names: Rc<Vec<String>>,
}

#[derive(Default)]
pub(super) struct Front {
    place: Option<Place>,
    /// The lines were asked for.
    source: bool,
    pub(super) shown: Shown,
    card: Option<(Entity<PropertyCard>, Subscription)>,
    /// What the card shows, for one state of the front matter.
    read: Option<(u64, String, Rows, Option<gpui::SharedString>)>,
    /// Height of the card and of the space around it.
    pub(super) height: Pixels,
    /// The card is under the title: its line. Otherwise it is above the first line.
    pub(super) host: Option<usize>,
    /// The keys go to the card at the next drawing: to its first row, or to its last one.
    enter: Option<bool>,
    /// The property to type a value for at the next drawing, once the note is the one it is of.
    wanted: Option<String>,
    /// The cell that has the keys must be in sight.
    pub(super) follow: bool,
    /// A text was loaded, when the note was at this path. Elsewhere now, it is another note: the keys go back to
    /// the text. The same one read again keeps what is being typed in its card.
    loaded: Option<gpui::SharedString>,
}

impl Front {
    /// Another text is loaded: a card again, whatever was asked for the one before.
    pub(super) fn load(&mut self) {
        self.source = false;
        self.loaded = self.place.as_ref().map(|place| place.path.clone());
    }

    /// What the layout depends on.
    pub(super) fn key(&self) -> (Shown, u32) {
        (self.shown, f32::from(self.height).to_bits())
    }

    /// Room of the card above the first line.
    pub(super) fn above(&self) -> Pixels {
        if self.shown == Shown::Text || self.host.is_some() { px(0.) } else { self.height }
    }
}

impl Editor {
    /// The note is one of the vault's, open in a pane: its front matter shows as a card.
    pub fn set_place(&mut self, place: Place, cx: &mut Context<Self>) {
        let same = |old: &Place| old.path == place.path && Rc::ptr_eq(&old.names, &place.names);
        if !self.front.place.as_ref().is_some_and(same) {
            self.front.place = Some(place);
            cx.notify();
        }
    }

    pub fn property_card(&self) -> Option<&Entity<PropertyCard>> {
        self.front.card.as_ref().map(|(card, _)| card).filter(|_| self.front.shown == Shown::Card)
    }

    /// The card to draw, or the line that says what is wrong.
    pub(super) fn front_card(&self) -> Option<gpui::AnyElement> {
        let (card, _) = self.front.card.as_ref().filter(|_| self.front.shown != Shown::Text)?;
        Some(card.clone().into_any_element())
    }

    /// The note has the keys, in its text or in its card.
    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.is_focused(window) || self.property_card().is_some_and(|card| card.read(cx).has_keys(window, cx))
    }

    /// The properties are being typed: in a cell of the card, or the caret is in their YAML.
    pub fn types_properties(&self, window: &Window, cx: &App) -> bool {
        let in_yaml = || self.focus.is_focused(window) && self.cursor() < md::front_matter(&self.content);
        in_yaml() || self.property_card().is_some_and(|card| card.read(cx).is_typed_in())
    }

    #[cfg(test)]
    pub fn front_shown(&self) -> Shown {
        self.front.shown
    }

    /// The card in place of the YAML, or the YAML in place of the card; the caret leaves the one that goes.
    pub fn toggle_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let meta = md::front_matter(&self.content);
        if meta == 0 {
            return self.add_property(window, cx);
        }
        if self.front.shown == Shown::Card {
            self.show_source(None, window, cx);
        } else {
            self.front.source = false;
            if self.cursor() < meta {
                self.more.clear();
                self.move_to(meta, cx);
            }
        }
        cx.notify();
    }

    /// The YAML, the caret on the property `key`, on the first one without it.
    pub(super) fn show_source(&mut self, key: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.front.source = true;
        let yaml = logic::front::block(&self.content).unwrap_or(0..0);
        let line = |key: &str| {
            let mut at = yaml.start;
            self.content[yaml.clone()].split_inclusive('\n').find_map(|line| {
                at += line.len();
                let name = line.trim_start().trim_start_matches(['"', '\'']);
                name.starts_with(key).then_some(at - line.len())
            })
        };
        let at = key.and_then(line).unwrap_or(yaml.start);
        self.more.clear();
        self.move_to(at, cx);
        window.focus(&self.focus, cx);
    }

    /// A property to add: the card shows, a name to type in its last row.
    pub fn add_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.readonly || self.front.place.is_none() || self.front.shown == Shown::Problem {
            return;
        }
        self.front.source = false;
        let meta = md::front_matter(&self.content);
        if self.cursor() < meta {
            self.move_to(meta, cx);
        }
        let card = self.card(window, cx);
        // The rows first: the new one comes after them.
        self.read_front(cx);
        card.update(cx, |card, cx| card.add(window, cx));
        cx.notify();
    }

    /// The value of the property `name` is to be typed: the card shows, the keys in its cell.
    pub fn ask_property(&mut self, name: String, cx: &mut Context<Self>) {
        self.front.wanted = Some(name);
        cx.notify();
    }

    fn ask_now(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.read_front(cx);
        let broken = self.front.read.as_ref().is_some_and(|(.., problem)| problem.is_some());
        if self.readonly || self.front.place.is_none() || broken {
            return;
        }
        self.front.source = false;
        let meta = md::front_matter(&self.content);
        if self.cursor() < meta {
            self.move_to(meta, cx);
        }
        let card = self.card(window, cx);
        // The rows first: it may be one of them.
        self.read_front(cx);
        card.update(cx, |card, cx| card.ask(name, window, cx));
    }

    fn card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<PropertyCard> {
        if let Some((card, _)) = &self.front.card {
            return card.clone();
        }
        let theme = self.theme;
        let card = cx.new(|cx| PropertyCard::new(theme, cx));
        let heard = cx.subscribe_in(&card, window, Self::on_card);
        self.front.card = Some((card.clone(), heard));
        card
    }

    /// Gives the card the properties of the text as it is, read again only if the front matter changed.
    fn read_front(&mut self, cx: &mut Context<Self>) {
        let same = |read: &(u64, String, Rows, _)| read.0 == self.revision;
        if !self.front.read.as_ref().is_some_and(same) {
            let text = &self.content[..md::front_matter(&self.content)];
            match &mut self.front.read {
                Some((revision, known, ..)) if known == text => *revision = self.revision,
                read => {
                    let problem = logic::front::front_matter_problem(text).map(Into::into);
                    let rows = Rc::new(logic::front::cells(text));
                    *read = Some((self.revision, text.to_string(), rows, problem));
                }
            }
        }
        let (Some((_, _, rows, problem)), Some((card, _)), Some(place)) =
            (&self.front.read, &self.front.card, &self.front.place)
        else {
            return;
        };
        let (rows, problem, place, theme) = (rows.clone(), problem.clone(), place.clone(), self.theme);
        card.update(cx, |card, cx| {
            card.set_place(place.path, place.names, theme, cx);
            card.show(rows, problem, cx);
        });
    }

    /// Before drawing: what stands for the front matter, and the card up to date.
    pub(super) fn settle_front(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.front.place.as_ref().map(|place| &place.path);
        let other = self.front.loaded.take().is_some_and(|was| path != Some(&was));
        if other {
            self.vim_loaded(true);
        }
        if other && let Some((card, _)) = &self.front.card {
            let held = card.read(cx).has_keys(window, cx);
            card.update(cx, |card, cx| card.forget(cx));
            if held {
                window.focus(&self.focus, cx);
            }
        }
        if let Some(name) = self.front.wanted.take() {
            self.ask_now(&name, window, cx);
        }
        let was = self.front.shown;
        self.front.shown = self.front_now(cx);
        if self.front.shown == Shown::Text {
            // The keys do not stay in a card that is gone.
            if let Some((card, _)) = &self.front.card
                && was == Shown::Card
                && card.read(cx).has_keys(window, cx)
            {
                window.focus(&self.focus, cx);
            }
            return;
        }
        let card = self.card(window, cx);
        self.read_front(cx);
        if let Some(first) = self.front.enter.take() {
            card.update(cx, |card, cx| card.enter(first, window, cx));
        }
    }

    fn front_now(&mut self, cx: &mut Context<Self>) -> Shown {
        if self.readonly || self.front.place.is_none() {
            return Shown::Text;
        }
        let meta = md::front_matter(&self.content);
        if meta == 0 {
            let adding = self.front.card.as_ref().is_some_and(|(card, _)| card.read(cx).adding());
            return if adding { Shown::Card } else { Shown::Text };
        }
        // The start of the selection, whichever end moves: its lines are never taken without being seen.
        let inside = |sel: &Range<usize>| sel.start < meta;
        // Nothing after the block, not even a line for the caret: its lines stay, but while the card is typed in.
        let typed = self.front.card.as_ref().is_some_and(|(card, _)| card.read(cx).is_typed_in());
        let last = !typed && !self.content[..meta].ends_with('\n');
        if last || inside(&self.sel) || self.more.iter().any(|(sel, _)| inside(sel)) {
            return Shown::Text;
        }
        self.read_front(cx);
        match &self.front.read {
            Some((.., Some(_))) => Shown::Problem,
            _ if self.front.source => Shown::Text,
            _ => Shown::Card,
        }
    }

    /// The lines of the front matter give their height to the card, under the title when the note starts with one.
    pub(super) fn seat_card(&mut self) {
        self.front.host = None;
        if self.front.shown == Shown::Card {
            let first = self.rows.iter().position(|row| row.kind != Kind::Meta && row.len > 0);
            self.front.host = first.filter(|&i| self.rows[i].kind == Kind::Heading(1));
        } else if self.front.place.is_none() {
            return;
        }
        let (carded, host, mut by) = (self.front.shown == Shown::Card, self.front.host, px(0.));
        for (i, row) in self.rows.iter_mut().enumerate() {
            row.y += by;
            let card = if Some(i) == host { self.front.height } else { px(0.) };
            let height = if carded && row.kind == Kind::Meta { px(0.) } else { row.height - row.card + card };
            by += height - row.height;
            (row.height, row.card) = (height, card);
        }
        self.total_y += by;
    }

    /// Up and down go through the card, where it is. The other moves stay in the text: only a click on the YAML
    /// button, a search or `Ctrl + Home` pressed twice reach the lines under the card.
    pub(super) fn go_to_card(&mut self, m: Motion, from: usize, to: usize, cx: &mut Context<Self>) -> bool {
        if self.front.shown != Shown::Card || !self.more.is_empty() {
            return false;
        }
        let meta = md::front_matter(&self.content);
        // The first line under the card.
        let under = self.front.host.map_or(meta, |host| self.rows.get(host + 1).map_or(usize::MAX, |row| row.start));
        let enter = match m {
            Motion::Up if from >= under && (to < under || to == from) => Some(false),
            Motion::Down if from < under && (to >= under || to == from) => Some(true),
            _ => None,
        };
        if enter.is_some() {
            self.front.enter = enter;
            cx.notify();
            return true;
        }
        if to < meta && !(m == Motion::DocStart && from == meta) {
            self.move_to(meta, cx);
            return true;
        }
        false
    }

    /// Deleting backwards at the start of the text would open the block hidden just before.
    pub(super) fn against_card(&self, back: bool) -> bool {
        back && self.front.shown == Shown::Card
            && self.sel.is_empty()
            && self.cursor() == md::front_matter(&self.content)
    }
}
