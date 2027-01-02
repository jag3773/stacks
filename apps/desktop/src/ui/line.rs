use std::ops::Range;

use gpui::{
    Action, App, Bounds, ClipboardItem, Context, HighlightStyle, InteractiveElement, StyledText, TextLayout,
    UTF16Selection, actions, canvas, div, fill, prelude::*, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::ui::keys::{Bind, bind};
use crate::ui::theme::Theme;

actions!(
    line,
    [
        Left,
        Right,
        WordLeft,
        WordRight,
        Start,
        End,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectStart,
        SelectEnd,
        SelectAll,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToStart,
        Copy,
        Cut,
        Paste
    ]
);

#[derive(Clone, Copy)]
pub enum To {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

const ROOM_FOR_A_KEY: usize = 4096;

#[derive(Default)]
pub struct Line {
    pub text: String,
    at: usize,
    anchor: usize,
    marked: Option<Range<usize>>,
    multiline: bool,
    secret: bool,
}

const DOT: &str = "•";

impl Line {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self { at: text.len(), anchor: text.len(), text, marked: None, multiline: false, secret: false }
    }

    pub fn multiline(text: impl Into<String>) -> Self {
        Self { multiline: true, ..Self::new(text) }
    }

    pub fn secret() -> Self {
        Self { text: String::with_capacity(ROOM_FOR_A_KEY), secret: true, ..Self::new("") }
    }

    pub fn drawn(&self, at: usize) -> usize {
        if self.secret { self.text[..at].chars().count() * DOT.len() } else { at }
    }

    pub fn meant(&self, at: usize) -> usize {
        if !self.secret {
            return at.min(self.text.len());
        }
        self.text.char_indices().nth(at / DOT.len()).map_or(self.text.len(), |(i, _)| i)
    }

    fn byte(&self, units: usize) -> usize {
        let mut count = 0;
        for (i, c) in self.text.char_indices() {
            if count >= units {
                return i;
            }
            count += c.len_utf16();
        }
        self.text.len()
    }

    fn units(&self, bytes: usize) -> usize {
        self.text[..bytes].encode_utf16().count()
    }

    pub fn marked_utf16(&self) -> Option<Range<usize>> {
        self.marked.clone().map(|r| self.units(r.start)..self.units(r.end))
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn unmark(&mut self) {
        if let Some(text) = self.marked.clone().map(|r| self.text[r].to_string()) {
            self.commit(None, &text);
        }
    }

    pub fn text_utf16(&self, range: Range<usize>) -> String {
        if self.secret {
            return DOT.repeat(range.end.min(self.units(self.text.len())).saturating_sub(range.start));
        }
        self.text[self.byte(range.start)..self.byte(range.end)].to_string()
    }

    fn aimed(&self, range: Option<Range<usize>>) -> Range<usize> {
        range.map(|r| self.byte(r.start)..self.byte(r.end)).or(self.marked.clone()).unwrap_or(self.selection())
    }

    pub fn compose(&mut self, range: Option<Range<usize>>, text: &str, selected: Option<Range<usize>>) {
        let aimed = self.aimed(range);
        self.text.replace_range(aimed.clone(), text);
        self.marked = (!text.is_empty()).then(|| aimed.start..aimed.start + text.len());
        let inside = |units: usize| {
            let mut passed = 0;
            text.char_indices()
                .find(|(_, c)| (passed >= units, passed += c.len_utf16()).0)
                .map_or(text.len(), |(i, _)| i)
        };
        self.at = aimed.start + selected.map_or(text.len(), |r| inside(r.end));
        self.anchor = self.at;
    }

    pub fn commit(&mut self, range: Option<Range<usize>>, text: &str) {
        let aimed = self.aimed(range);
        (self.anchor, self.at) = (aimed.start, aimed.end);
        self.insert(text);
    }

    pub fn cursor(&self) -> usize {
        self.at
    }

    pub fn selection(&self) -> Range<usize> {
        self.at.min(self.anchor)..self.at.max(self.anchor)
    }

    fn target(&self, to: To) -> usize {
        let at = self.at;
        match to {
            To::WordLeft if self.secret => 0,
            To::WordRight if self.secret => self.text.len(),
            To::Left => self.text[..at].grapheme_indices(true).next_back().map_or(0, |(i, _)| i),
            To::Right => self.text[at..].graphemes(true).next().map_or(at, |g| at + g.len()),
            To::WordLeft => self.text[..at]
                .split_word_bound_indices()
                .rev()
                .find(|(_, w)| !w.trim().is_empty())
                .map_or(0, |(i, _)| i),
            To::WordRight => self.text[at..]
                .split_word_bound_indices()
                .find(|(_, w)| !w.trim().is_empty())
                .map_or(self.text.len(), |(i, w)| at + i + w.len()),
            To::Start => self.text[..at].rfind('\n').map_or(0, |i| i + 1),
            To::End => self.text[at..].find('\n').map_or(self.text.len(), |i| at + i),
        }
    }

    pub fn go(&mut self, to: To, select: bool) {
        let chosen = self.selection();
        self.at = match to {
            To::Left if !select && !chosen.is_empty() => chosen.start,
            To::Right if !select && !chosen.is_empty() => chosen.end,
            _ => self.target(to),
        };
        if !select {
            self.anchor = self.at;
        }
    }

    pub fn place(&mut self, at: usize) {
        self.at = (0..=at.min(self.text.len())).rev().find(|&i| self.text.is_char_boundary(i)).unwrap_or(0);
        self.anchor = self.at;
    }

    pub fn extend(&mut self, at: usize) {
        let anchor = self.anchor;
        self.place(at);
        self.anchor = anchor;
    }

    pub fn select_word(&mut self, at: usize) {
        let at = at.min(self.text.len());
        let (start, word) =
            self.text.split_word_bound_indices().find(|(i, w)| at < i + w.len()).unwrap_or((self.text.len(), ""));
        (self.anchor, self.at) = (start, start + word.len());
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.at) = (0, self.text.len());
    }

    pub fn insert(&mut self, text: &str) {
        let text = if self.multiline {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.replace("\r\n", " ").replace(['\n', '\r'], " ")
        };
        self.marked = None;
        let chosen = self.selection();
        self.text.replace_range(chosen.clone(), &text);
        self.at = chosen.start + text.len();
        self.anchor = self.at;
    }

    pub fn delete(&mut self, to: To) {
        if self.selection().is_empty() {
            self.anchor = self.target(to);
        }
        self.insert("");
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn utf16(&self) -> UTF16Selection {
        let chosen = self.selection();
        let units = |to: usize| self.text[..to].encode_utf16().count();
        UTF16Selection { range: units(chosen.start)..units(chosen.end), reversed: self.at < self.anchor }
    }

    pub fn shown(&self, t: Theme) -> (gpui::Div, TextLayout) {
        let text = match (self.text.is_empty(), self.secret) {
            (true, _) => " ".to_string(),
            (false, true) => DOT.repeat(self.text.chars().count()),
            (false, false) => self.text.clone(),
        };
        let seen = |r: Range<usize>| self.drawn(r.start)..self.drawn(r.end);
        let marked = self.marked.clone().map(seen);
        let chosen = Some(seen(self.selection())).filter(|chosen| !chosen.is_empty());
        let composing = marked.clone().map(|r| {
            (
                r,
                HighlightStyle {
                    underline: Some(gpui::UnderlineStyle { thickness: t.px(1.), color: Some(t.text), wavy: false }),
                    ..Default::default()
                },
            )
        });
        let picked = chosen
            .filter(|c| marked.as_ref().is_none_or(|m| c.end <= m.start || c.start >= m.end))
            .map(|c| (c, HighlightStyle { background_color: Some(t.selection), ..Default::default() }));
        let mut highlights: Vec<_> = composing.into_iter().chain(picked).collect();
        highlights.sort_by_key(|(r, _)| r.start);
        let styled = StyledText::new(text).with_highlights(highlights);
        let (layout, at) = (styled.layout().clone(), self.drawn(self.at));
        let caret = canvas(|_, _, _| (), {
            let layout = layout.clone();
            move |_, _, window, _| {
                if let Some(origin) = layout.position_for_index(at) {
                    window.paint_quad(fill(Bounds::new(origin, size(t.px(1.5), layout.line_height())), t.accent));
                }
            }
        });
        (div().relative().child(styled).child(caret.absolute().size_0()), layout)
    }
}

pub fn bindings(word: &str) -> Vec<Bind> {
    let c = Some(super::keys::context::LINE);
    let mut all = vec![
        bind("left", &Left, c),
        bind("right", &Right, c),
        bind(&format!("{word}-left"), &WordLeft, c),
        bind(&format!("{word}-right"), &WordRight, c),
        bind("home", &Start, c),
        bind("end", &End, c),
        bind("shift-left", &SelectLeft, c),
        bind("shift-right", &SelectRight, c),
        bind(&format!("{word}-shift-left"), &SelectWordLeft, c),
        bind(&format!("{word}-shift-right"), &SelectWordRight, c),
        bind("shift-home", &SelectStart, c),
        bind("shift-end", &SelectEnd, c),
        bind("secondary-a", &SelectAll, c),
        bind("backspace", &Backspace, c),
        bind("delete", &Delete, c),
        bind(&format!("{word}-backspace"), &DeleteWordLeft, c),
        bind(&format!("{word}-delete"), &DeleteWordRight, c),
        bind("secondary-c", &Copy, c),
        bind("secondary-x", &Cut, c),
        bind("secondary-v", &Paste, c),
    ];
    if cfg!(target_os = "macos") {
        all.extend([
            bind("cmd-left", &Start, c),
            bind("cmd-right", &End, c),
            bind("cmd-shift-left", &SelectStart, c),
            bind("cmd-shift-right", &SelectEnd, c),
            bind("cmd-backspace", &DeleteToStart, c),
        ]);
    }
    all
}

pub fn keys<E: InteractiveElement, V: 'static>(
    el: E,
    cx: &Context<V>,
    line: fn(&mut V) -> Option<&mut Line>,
    changed: fn(&mut V, &mut Context<V>),
) -> E {
    type Act = fn(&mut Line, &mut App) -> bool;
    fn on<A: Action, E: InteractiveElement, V: 'static>(
        el: E,
        cx: &Context<V>,
        line: fn(&mut V) -> Option<&mut Line>,
        changed: fn(&mut V, &mut Context<V>),
        act: Act,
    ) -> E {
        el.on_action(cx.listener(move |this, _: &A, _, cx| {
            let Some(line) = line(this) else {
                return;
            };
            if act(line, cx) {
                changed(this, cx);
            }
            cx.notify();
        }))
    }
    type Handler<E, V> = fn(E, &Context<V>, fn(&mut V) -> Option<&mut Line>, fn(&mut V, &mut Context<V>), Act) -> E;
    let moves: [(Handler<E, V>, Act); 21] = [
        (on::<Left, E, V>, |l, _| (l.go(To::Left, false), false).1),
        (on::<Right, E, V>, |l, _| (l.go(To::Right, false), false).1),
        (on::<WordLeft, E, V>, |l, _| (l.go(To::WordLeft, false), false).1),
        (on::<WordRight, E, V>, |l, _| (l.go(To::WordRight, false), false).1),
        (on::<Start, E, V>, |l, _| (l.go(To::Start, false), false).1),
        (on::<End, E, V>, |l, _| (l.go(To::End, false), false).1),
        (on::<SelectLeft, E, V>, |l, _| (l.go(To::Left, true), false).1),
        (on::<SelectRight, E, V>, |l, _| (l.go(To::Right, true), false).1),
        (on::<SelectWordLeft, E, V>, |l, _| (l.go(To::WordLeft, true), false).1),
        (on::<SelectWordRight, E, V>, |l, _| (l.go(To::WordRight, true), false).1),
        (on::<SelectStart, E, V>, |l, _| (l.go(To::Start, true), false).1),
        (on::<SelectEnd, E, V>, |l, _| (l.go(To::End, true), false).1),
        (on::<SelectAll, E, V>, |l, _| (l.select_all(), false).1),
        (on::<Backspace, E, V>, |l, _| (l.delete(To::Left), true).1),
        (on::<Delete, E, V>, |l, _| (l.delete(To::Right), true).1),
        (on::<DeleteWordLeft, E, V>, |l, _| (l.delete(To::WordLeft), true).1),
        (on::<DeleteWordRight, E, V>, |l, _| (l.delete(To::WordRight), true).1),
        (on::<DeleteToStart, E, V>, |l, _| (l.delete(To::Start), true).1),
        (on::<Copy, E, V>, |l, cx| {
            if l.secret {
                return false;
            }
            (cx.write_to_clipboard(ClipboardItem::new_string(l.selected().to_string())), false).1
        }),
        (on::<Cut, E, V>, |l, cx| {
            if l.secret {
                return false;
            }
            (cx.write_to_clipboard(ClipboardItem::new_string(l.selected().to_string())), l.insert(""), true).2
        }),
        (on::<Paste, E, V>, |l, cx| {
            cx.read_from_clipboard().and_then(|item| item.text()).map(|text| l.insert(&text)).is_some()
        }),
    ];
    moves.into_iter().fold(el, |el, (on, act)| on(el, cx, line, changed, act))
}

pub trait LineInput: Sized + 'static {
    fn line(&self) -> Option<&Line>;
    fn line_mut(&mut self) -> Option<&mut Line>;
    fn edited(&mut self, cx: &mut Context<Self>);
    fn start(&mut self, _text: &str, _cx: &mut Context<Self>) -> bool {
        false
    }
}

macro_rules! line_input {
    ($view:ty) => {
        impl gpui::EntityInputHandler for $view {
            fn text_for_range(
                &mut self,
                range: std::ops::Range<usize>,
                _: &mut Option<std::ops::Range<usize>>,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> Option<String> {
                Some($crate::ui::line::LineInput::line(self)?.text_utf16(range))
            }

            fn selected_text_range(
                &mut self,
                _: bool,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> Option<gpui::UTF16Selection> {
                Some(
                    $crate::ui::line::LineInput::line(self)
                        .map_or(gpui::UTF16Selection { range: 0..0, reversed: false }, |line| line.utf16()),
                )
            }

            fn marked_text_range(
                &self,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> Option<std::ops::Range<usize>> {
                $crate::ui::line::LineInput::line(self)?.marked_utf16()
            }

            fn unmark_text(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) {
                if let Some(line) = $crate::ui::line::LineInput::line_mut(self) {
                    line.unmark();
                }
            }

            fn replace_text_in_range(
                &mut self,
                range: Option<std::ops::Range<usize>>,
                text: &str,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) {
                if $crate::ui::line::LineInput::line(self).is_none()
                    && !$crate::ui::line::LineInput::start(self, text, cx)
                {
                    return;
                }
                if let Some(line) = $crate::ui::line::LineInput::line_mut(self) {
                    line.commit(range, text);
                    $crate::ui::line::LineInput::edited(self, cx);
                }
            }

            fn replace_and_mark_text_in_range(
                &mut self,
                range: Option<std::ops::Range<usize>>,
                text: &str,
                selected: Option<std::ops::Range<usize>>,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) {
                if $crate::ui::line::LineInput::line(self).is_none()
                    && !$crate::ui::line::LineInput::start(self, text, cx)
                {
                    return;
                }
                if let Some(line) = $crate::ui::line::LineInput::line_mut(self) {
                    line.compose(range, text, selected);
                    $crate::ui::line::LineInput::edited(self, cx);
                }
            }

            fn bounds_for_range(
                &mut self,
                _: std::ops::Range<usize>,
                _: gpui::Bounds<gpui::Pixels>,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> Option<gpui::Bounds<gpui::Pixels>> {
                None
            }

            fn character_index_for_point(
                &mut self,
                _: gpui::Point<gpui::Pixels>,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> Option<usize> {
                None
            }
        }
    };
}
pub(crate) use line_input;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_a_line() {
        let mut line = Line::new("Éclair or croissant");
        line.delete(To::WordLeft);
        assert_eq!((line.text.as_str(), line.cursor()), ("Éclair or ", 11));
        line.delete(To::WordLeft);
        assert_eq!(line.text, "Éclair ");
        line.go(To::Start, false);
        line.go(To::Right, true);
        assert_eq!((line.selected(), line.utf16().range), ("É", 0..1));
        line.insert("E");
        assert_eq!((line.text.as_str(), line.cursor()), ("Eclair ", 1));
        line.go(To::WordRight, true);
        assert_eq!(line.selected(), "clair");
        line.go(To::Left, false);
        assert_eq!((line.cursor(), line.selection()), (1, 1..1));
        line.delete(To::Left);
        line.delete(To::Left);
        assert_eq!(line.text, "clair ");
        line.select_all();
        line.insert("a\nb");
        assert_eq!(line.text, "a b");
        line.place(99);
        line.delete(To::Right);
        assert_eq!((line.text.as_str(), line.cursor()), ("a b", 3));
        let mut accent = Line::new("é");
        accent.place(1);
        assert_eq!(accent.cursor(), 0);
    }

    #[test]
    fn a_secret_is_drawn_as_dots_and_edited_as_any_line() {
        let mut line = Line::secret();
        line.insert("kéy ï 2");
        assert_eq!(line.text_utf16(0..3), "•••");
        assert_eq!(line.text_utf16(0..99), "•".repeat(7));
        assert_eq!((line.drawn(line.text.len()), line.meant(6)), (21, 3));
        line.place(line.meant(9));
        assert_eq!(line.cursor(), "kéy".len());
        line.go(To::WordLeft, false);
        assert_eq!(line.cursor(), 0, "where its words are is not shown");
        line.delete(To::WordRight);
        assert!(line.text.is_empty());
    }

    #[test]
    fn edits_several_lines() {
        let mut label = Line::multiline("Alpha\nBeta");
        label.go(To::Start, false);
        assert_eq!(label.cursor(), 6);
        label.go(To::End, true);
        assert_eq!(label.selected(), "Beta");
        label.insert("Gamma\r\nDelta");
        assert_eq!(label.text, "Alpha\nGamma\nDelta");
        label.place(2);
        label.go(To::End, false);
        assert_eq!(label.cursor(), 5);
        label.extend(9);
        assert_eq!(label.selected(), "\nGam");
        label.extend(0);
        assert_eq!(label.selected(), "Alpha");
        let mut words = Line::multiline("café  naïve😀 done");
        words.select_word(3);
        assert_eq!(words.selected(), "café");
        words.select_word(5);
        assert_eq!(words.selected(), "  ");
        words.select_word(words.text.len() - 1);
        assert_eq!(words.selected(), "done");
        words.select_word(999);
        assert_eq!(words.selected(), "");
        let mut empty = Line::multiline("");
        empty.select_word(0);
        empty.go(To::Start, false);
        empty.go(To::End, true);
        assert_eq!((empty.selected(), empty.cursor()), ("", 0));
        let mut one = Line::new("a b");
        one.place(1);
        one.go(To::Start, false);
        assert_eq!(one.cursor(), 0);
    }

    #[test]
    fn composes_with_an_input_method() {
        let mut line = Line::new("a ");
        line.compose(None, "k", None);
        line.compose(None, "か", None);
        assert_eq!((line.text.as_str(), line.marked_utf16()), ("a か", Some(2..3)));
        line.compose(None, "かな", Some(2..2));
        assert_eq!((line.text.as_str(), line.marked_utf16(), line.cursor()), ("a かな", Some(2..4), 8));
        line.commit(None, "仮名");
        assert_eq!((line.text.as_str(), line.marked_utf16(), line.cursor()), ("a 仮名", None, 8));
        line.compose(None, "^", None);
        line.commit(None, "ê");
        assert_eq!(line.text, "a 仮名ê");
        line.compose(None, "^", None);
        line.compose(None, "", None);
        assert_eq!((line.text.as_str(), line.marked_utf16()), ("a 仮名ê", None));
        let mut line = Line::new("x😀y");
        line.commit(Some(1..3), "z");
        assert_eq!(line.text, "xzy");
        assert_eq!(line.text_utf16(0..2), "xz");
    }
}
