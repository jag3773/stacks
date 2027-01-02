use super::{cursor::Motion, *};
use crate::views::properties::{PropertyCard, Rows};
use gpui::Subscription;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Shown {
    #[default]
    Text,
    Card,
    Problem,
}

#[derive(Clone)]
pub struct Place {
    pub path: gpui::SharedString,
    pub names: Rc<Vec<String>>,
}

#[derive(Default)]
pub(super) struct Front {
    place: Option<Place>,
    source: bool,
    pub(super) shown: Shown,
    card: Option<(Entity<PropertyCard>, Subscription)>,
    read: Option<(u64, String, Rows, Option<gpui::SharedString>)>,
    pub(super) height: Pixels,
    pub(super) host: Option<usize>,
    enter: Option<bool>,
    wanted: Option<String>,
    pub(super) follow: bool,
    loaded: Option<gpui::SharedString>,
}

impl Front {
    pub(super) fn load(&mut self) {
        self.source = false;
        self.loaded = self.place.as_ref().map(|place| place.path.clone());
    }

    pub(super) fn key(&self) -> (Shown, u32) {
        (self.shown, f32::from(self.height).to_bits())
    }

    pub(super) fn above(&self) -> Pixels {
        if self.shown == Shown::Text || self.host.is_some() { px(0.) } else { self.height }
    }
}

impl Editor {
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

    pub(super) fn front_card(&self) -> Option<gpui::AnyElement> {
        let (card, _) = self.front.card.as_ref().filter(|_| self.front.shown != Shown::Text)?;
        Some(card.clone().into_any_element())
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.is_focused(window) || self.property_card().is_some_and(|card| card.read(cx).has_keys(window, cx))
    }

    pub fn types_properties(&self, window: &Window, cx: &App) -> bool {
        let in_yaml = || self.focus.is_focused(window) && self.cursor() < md::front_matter(&self.content);
        in_yaml() || self.property_card().is_some_and(|card| card.read(cx).is_typed_in())
    }

    #[cfg(test)]
    pub fn front_shown(&self) -> Shown {
        self.front.shown
    }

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
        self.read_front(cx);
        card.update(cx, |card, cx| card.add(window, cx));
        cx.notify();
    }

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
        let inside = |sel: &Range<usize>| sel.start < meta;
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

    pub(super) fn go_to_card(&mut self, m: Motion, from: usize, to: usize, cx: &mut Context<Self>) -> bool {
        if self.front.shown != Shown::Card || !self.more.is_empty() {
            return false;
        }
        let meta = md::front_matter(&self.content);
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

    pub(super) fn against_card(&self, back: bool) -> bool {
        back && self.front.shown == Shown::Card
            && self.sel.is_empty()
            && self.cursor() == md::front_matter(&self.content)
    }
}
