//! The keys on their way in: caught before the shortcuts, given to `logic::vim`, or let through.

use super::*;
use gpui::Keystroke;
use logic::vim::{EditOp, Key, KeyCode, feed, timeout};

/// How long a key that may start a longer mapping waits for the next one.
const WAIT: Duration = Duration::from_secs(1);

impl Editor {
    /// The keys typed while the note has the input, before any shortcut sees them. The fields around the note (its
    /// properties, the search bar) have the input for themselves, and never come here.
    pub(in crate::views::editor) fn catch_keys(cx: &mut Context<Self>) -> Subscription {
        let me = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let Some(editor) = me.upgrade().filter(|editor| editor.read(cx).focus.is_focused(window)) else { return };
            if editor.update(cx, |editor, cx| editor.vim_key(&event.keystroke, window, cx)) {
                cx.stop_propagation();
            }
        })
    }

    /// Whether Vim took the key.
    fn vim_key(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Letters being composed belong to the input method.
        if self.marked.is_some() || self.vim.as_ref().is_none_or(|vim| vim.passing) {
            return false;
        }
        let (typed, on) = (stroke.key_char.as_deref(), stroke.modifiers);
        let Some(key) = Key::typed(&stroke.key, typed, on.control, on.shift, on.alt, on.platform) else {
            return false;
        };
        let escape = key == Key::named(KeyCode::Escape);
        // In insert mode Escape first closes what is open: a list of names, the search bar, the other cursors.
        if escape && !self.vim_commands() && self.cancel(cx) {
            return true;
        }
        self.feed_vim(Some(&key), Some(window), cx)
    }

    /// Text that comes without a key, from an input method. In normal mode its letters are commands.
    pub(in crate::views::editor) fn vim_text(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.vim_commands() || self.vim.as_ref().is_some_and(|vim| vim.passing) {
            return false;
        }
        for c in text.chars() {
            if !self.feed_vim(Some(&Key::char(c)), Some(window), cx) {
                self.type_text(None, c.encode_utf8(&mut [0; 4]), cx);
            }
        }
        true
    }

    /// Whether what is typed goes to an input method first: not the commands.
    pub(in crate::views::editor) fn vim_reads_text(&self) -> bool {
        self.vim.is_none() || self.vim_state().is_some_and(|state| state.takes_text())
    }

    /// Keys held for a mapping mean what they mean alone, now: the note is left, saved or clicked.
    pub(in crate::views::editor) fn flush_vim(&mut self, cx: &mut Context<Self>) {
        if self.vim_state().is_some_and(|state| state.waiting()) {
            self.feed_vim(None, None, cx);
        }
    }

    /// Gives a key to Vim, or with none the end of the wait, and does what it asks. False when the key is not its.
    fn feed_vim(&mut self, key: Option<&Key>, window: Option<&mut Window>, cx: &mut Context<Self>) -> bool {
        if !self.own_vim(cx) {
            return false;
        }
        self.settle_vim();
        let Some(vim) = &mut self.vim else { return false };
        let shared = vim.shared.clone();
        let mut state = shared.state.borrow_mut();
        let inserting = state.mode() == Mode::Insert;
        (vim.said, vim.wait) = (None, None);
        if !inserting {
            vim.step = Step::Open;
        }
        if key.is_some_and(|key| state.wants_clipboard(key))
            && let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
        {
            state.set_clipboard(&text.replace("\r\n", "\n"));
        }
        let ops = match key {
            Some(key) => feed(&mut state, key, &self.page()),
            None => timeout(&mut state, &self.page()),
        };
        let waiting = state.waiting();
        drop(state);
        // Nothing for Vim to leave: Escape closes the search bar, or a message of the window.
        let idle = ops.is_empty() && !waiting && key == Some(&Key::named(KeyCode::Escape));
        let taken = self.carry_out(ops, inserting, key, window.is_some(), cx);
        if waiting && let Some(window) = window {
            let wait = cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(WAIT).await;
                this.update_in(cx, |this, window, cx| this.feed_vim(None, Some(window), cx)).ok();
            });
            if let Some(vim) = &mut self.vim {
                vim.wait = Some(wait);
            }
        } else if let Some(window) = window {
            self.pass_on(window, cx);
        }
        let done = self.vim_state().is_some_and(|state| state.mode() != Mode::Insert);
        let sel = self.sel.clone();
        if let Some(vim) = &mut self.vim {
            vim.left = sel;
            if done {
                vim.step = Step::Closed;
                self.last_edit = None;
            }
        }
        cx.notify();
        taken && !idle
    }

    /// This editor takes the keys: the one that had them before goes back to normal mode.
    fn own_vim(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(vim) = &self.vim else { return false };
        if self.vim_state().is_some() {
            return true;
        }
        let shared = vim.shared.clone();
        let before = shared.owner.borrow().clone();
        if let Some(before) = before.and_then(|before| before.upgrade()) {
            before.update(cx, |before, cx| {
                before.flush_vim(cx);
                before.vim_loaded(true);
                cx.notify();
            });
        }
        *shared.owner.borrow_mut() = Some(cx.weak_entity());
        shared.state.borrow_mut().reset();
        true
    }

    /// Tells Vim what was done without it since its last key.
    fn settle_vim(&mut self) {
        let base = self.vim_base();
        let Some(vim) = &mut self.vim else { return };
        let shared = vim.shared.clone();
        let mut state = shared.state.borrow_mut();
        let moved = std::mem::replace(&mut vim.base, base) != base;
        let (mode, same) = (state.mode(), vim.left == self.sel);
        if mode == Mode::Insert {
            if moved {
                state.cursor_moved();
            }
            return;
        }
        let visual = mode != Mode::Normal;
        if self.sel.is_empty() {
            if visual && (moved || !same) {
                state.reset();
            }
        } else if !visual || moved || !same {
            let (start, end) = (self.sel.start.max(base) - base, self.sel.end.max(base) - base);
            state.select(start..end, self.reversed, &self.page());
        }
    }
}

/// The window's name for a key a mapping leads to.
pub(in crate::views::editor) fn stroke(key: &Key) -> Keystroke {
    let name = match key.code {
        KeyCode::Char(' ') => "space".to_string(),
        KeyCode::Char(c) => c.to_lowercase().to_string(),
        KeyCode::Escape => "escape".into(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::Backspace => "backspace".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pageup".into(),
        KeyCode::PageDown => "pagedown".into(),
    };
    let shift = key.shift || matches!(key.code, KeyCode::Char(c) if c.is_uppercase());
    let modifiers = gpui::Modifiers { control: key.ctrl, alt: key.alt, shift, platform: key.cmd, function: false };
    Keystroke { modifiers, key: name, key_char: None }
}

/// The key goes to the window as if Vim mode were off.
pub(in crate::views::editor) fn passes(op: &EditOp, key: Option<&Key>) -> bool {
    matches!(op, EditOp::Pass(passed) if Some(passed) == key)
}
