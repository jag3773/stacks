//! What the card of the properties asks, written in the text of the note: a step to undo, and nothing else moves.

use super::*;
use crate::views::properties::{CardEvent, Exit, PropertyCard};

impl Editor {
    pub(super) fn on_card(
        &mut self,
        _: &Entity<PropertyCard>,
        event: &CardEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            CardEvent::Set(..) | CardEvent::Rename(..) => self.apply_card(event, cx),
            CardEvent::Remove(key) => {
                let new = logic::front::remove_property(&self.content, key);
                self.write_front(&new, true, cx);
                if md::front_matter(&new) == 0 {
                    window.focus(&self.focus, cx);
                }
            }
            CardEvent::Undo => self.undo(cx),
            CardEvent::Redo => self.redo(cx),
            CardEvent::Source(key) => self.show_source(key.as_deref(), window, cx),
            CardEvent::Open(link, aside) => {
                let link = link.clone();
                cx.emit(if *aside { EditorEvent::OpenAside(link) } else { EditorEvent::Open(link) });
            }
            CardEvent::Moved => self.front.follow = true,
            CardEvent::Leave(exit) => {
                window.focus(&self.focus, cx);
                let host = self.front.host.and_then(|host| Some((self.rows.get(host)?, self.rows.get(host + 1))));
                let to = match (exit, host) {
                    (Exit::Back, _) => None,
                    (Exit::Above, Some((title, _))) => Some(title.start + title.len),
                    (Exit::Above, None) => None,
                    (Exit::Below, Some((_, next))) => next.map(|row| row.start),
                    (Exit::Below, None) => Some(md::front_matter(&self.content)),
                };
                if let Some(to) = to {
                    self.move_to(to, cx);
                }
            }
        }
        cx.notify();
    }

    /// A value or a name typed in the card.
    fn apply_card(&mut self, change: &CardEvent, cx: &mut Context<Self>) {
        use logic::front::{rename_property, set_property};
        let text = &self.content;
        match change {
            CardEvent::Set(key, value) => {
                let new = set_property(text, key, value);
                let same = logic::front::get_property(text, key).as_ref() == Some(value);
                self.write_front(&new, !same, cx);
            }
            CardEvent::Rename(_, to) if logic::front::get_property(text, to).is_some() => {
                let said = tr("The note already has a property called", "La note a déjà une propriété nommée");
                cx.emit(EditorEvent::Failed(format!("{said} {}", logic::lang::quoted(to))));
            }
            CardEvent::Rename(from, to) => {
                let new = rename_property(text, from, to);
                self.write_front(&new, true, cx);
            }
            _ => {}
        }
    }

    /// The note is about to be left or its window closed: what is typed in the card, or held by a Vim mapping, is
    /// kept. True when it changed the note.
    pub fn keep_card(&mut self, cx: &mut Context<Self>) -> bool {
        let before = self.revision;
        self.flush_vim(cx);
        let change = self.property_card().cloned().and_then(|card| card.update(cx, |card, cx| card.typed_change(cx)));
        if let Some(change) = &change {
            self.apply_card(change, cx);
        }
        self.revision != before
    }

    /// The note with a property rewritten elsewhere (a list view): `new` differs from the text by it alone.
    pub fn set_front(&mut self, new: &str, cx: &mut Context<Self>) {
        self.write_front(new, true, cx);
        cx.notify();
    }

    /// The note with other properties: what differs is one step to undo, and nothing else moves. `wanted`: something
    /// should differ, and a value the YAML cannot take is said.
    fn write_front(&mut self, new: &str, wanted: bool, cx: &mut Context<Self>) {
        let old = &self.content;
        if new == old {
            if wanted {
                let said = tr("This property could not be written", "Cette propriété n'a pas pu être écrite");
                cx.emit(EditorEvent::Failed(said.to_string()));
            }
            return;
        }
        let mut from = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
        while !old.is_char_boundary(from) || !new.is_char_boundary(from) {
            from -= 1;
        }
        let mut same = old[from..].bytes().rev().zip(new[from..].bytes().rev()).take_while(|(a, b)| a == b).count();
        while !old.is_char_boundary(old.len() - same) || !new.is_char_boundary(new.len() - same) {
            same -= 1;
        }
        let (range, text) = (from..old.len() - same, new[from..new.len() - same].to_string());
        // The caret keeps its place in the body, whatever the block became.
        let body = |text: &str, at: usize| at.saturating_sub(md::front_matter(text));
        let (sel, reversed) = (body(old, self.sel.start)..body(old, self.sel.end), self.reversed);
        let meta = md::front_matter(new);
        self.push_undo(true);
        let held = std::mem::replace(&mut self.held, true);
        self.splice(range, &text, cx);
        self.held = held;
        (self.sel, self.reversed) = (sel.start + meta..sel.end + meta, reversed);
        self.reveal = false;
    }
}
