//! Vim mode in the editor. `logic::vim` decides what the keys mean; here they are caught (`keys.rs`), what it asks
//! for is carried out (`apply.rs`) and the note is read and the cursor drawn (`page.rs`). Without the setting an
//! editor holds nothing of it, and works as it does without Vim.

mod apply;
mod keys;
mod page;

use std::cell::{Ref, RefCell};

use super::*;
use gpui::{EntityId, Subscription, Task, WeakEntity};
use logic::vim::{Mode, VimState, Vimrc};

/// Vim mode of the whole window: the registers, `.` and the last search pass from one note to the next. The editor
/// that takes the keys owns it; the others are in normal mode.
#[derive(Default)]
pub struct VimKeys {
    state: RefCell<VimState>,
    owner: RefCell<Option<WeakEntity<Editor>>>,
}

impl VimKeys {
    /// Takes the mappings and options of the vault's `.obsidian.vimrc`.
    pub fn configure(&self, rc: &Vimrc) {
        self.state.borrow_mut().configure(rc);
    }
}

/// The undo step of a Vim command, or of a whole insertion.
#[derive(Clone, Copy, Default, PartialEq)]
enum Step {
    /// None under way: the editor groups the changes as it does without Vim.
    #[default]
    Closed,
    /// Under way, the text not changed yet.
    Open,
    /// The text before it is kept: every other change joins the step.
    Kept,
}

/// What one editor holds of Vim mode.
pub(super) struct Vim {
    shared: Rc<VimKeys>,
    me: EntityId,
    _keys: Subscription,
    step: Step,
    /// The selection as Vim left it. Another one was made with the pointer or an app shortcut.
    left: Range<usize>,
    /// Where the text Vim sees starts: after a front matter that shows as a card.
    base: usize,
    /// The pattern searched last, lit in the note until `:noh`.
    lit: Option<regex::Regex>,
    /// What the last command had to say.
    said: Option<String>,
    /// Ends the wait for the rest of a mapping.
    wait: Option<Task<()>>,
    /// A key a mapping stands for is on its way to the window: it is not for Vim.
    passing: bool,
    /// Those keys, until the operations around them are done.
    passed: Vec<logic::vim::Key>,
}

/// What the status line shows of Vim mode.
pub struct VimStatus {
    pub mode: &'static str,
    /// The line typed after `:`, `/` or `?`.
    pub prompt: Option<String>,
    /// What the last command had to say.
    pub said: Option<String>,
    /// The keys of the command under way.
    pub keys: String,
}

impl Editor {
    /// Vim mode on, with what the editors of the window share, or off.
    pub fn set_vim(&mut self, shared: Option<Rc<VimKeys>>, cx: &mut Context<Self>) {
        if self.vim.is_some() == shared.is_some() || self.readonly {
            return;
        }
        self.flush_vim(cx);
        self.vim = shared.map(|shared| {
            Box::new(Vim {
                shared,
                me: cx.entity_id(),
                _keys: Self::catch_keys(cx),
                step: Step::Closed,
                left: 0..0,
                base: 0,
                lit: None,
                said: None,
                wait: None,
                passing: false,
                passed: Vec::new(),
            })
        });
        cx.notify();
    }

    /// The state, when this editor is the one that owns it.
    fn vim_state(&self) -> Option<Ref<'_, VimState>> {
        let vim = self.vim.as_ref()?;
        let mine = vim.shared.owner.borrow().as_ref().is_some_and(|owner| owner.entity_id() == vim.me);
        mine.then(|| vim.shared.state.borrow())
    }

    /// The mode as the user sees it; nothing without Vim. A selection made with the pointer is a visual one.
    fn vim_mode(&self) -> Option<Mode> {
        self.vim.as_ref()?;
        Some(match self.vim_state().map_or(Mode::Normal, |state| state.mode()) {
            Mode::Normal if !self.sel.is_empty() => Mode::Visual,
            Mode::Visual | Mode::VisualLine if self.sel.is_empty() && !self.content.is_empty() => {
                // An empty line selected in the last place of the note paints nothing.
                if self.vim.as_ref().is_some_and(|vim| vim.left == self.sel) { Mode::Visual } else { Mode::Normal }
            }
            mode => mode,
        })
    }

    /// The keys are commands: nothing is typed in the text, no list of names opens.
    pub(super) fn vim_commands(&self) -> bool {
        self.vim_mode().is_some_and(|mode| mode != Mode::Insert)
    }

    pub fn vim_status(&self) -> Option<VimStatus> {
        let mode = match self.vim_mode()? {
            Mode::Normal => tr("Normal", "Normal"),
            Mode::Insert => tr("Insert", "Insertion"),
            Mode::Visual => tr("Visual", "Visuel"),
            Mode::VisualLine => tr("Visual line", "Visuel, lignes"),
        };
        let state = self.vim_state();
        let prompt = state.as_ref().and_then(|state| state.prompt());
        // The sign that opened the prompt is in it already.
        let keys = state
            .as_ref()
            .map(|state| if prompt.is_some() { state.held() } else { format!("{}{}", state.pending(), state.held()) });
        Some(VimStatus {
            mode,
            prompt,
            said: self.vim.as_ref().and_then(|vim| vim.said.clone()),
            keys: keys.unwrap_or_default(),
        })
    }

    /// Whether a change must be kept as a step to undo: Vim's own steps decide while one is under way.
    pub(super) fn vim_keeps(&mut self) -> Option<bool> {
        let step = &mut self.vim.as_mut()?.step;
        match step {
            Step::Closed => None,
            Step::Open => {
                *step = Step::Kept;
                Some(true)
            }
            Step::Kept => Some(false),
        }
    }

    /// After an undo or a redo: what is typed next is a step of its own, and no selection is left behind.
    pub(super) fn vim_undid(&mut self) {
        let commands = self.vim_commands();
        if let Some(vim) = &mut self.vim {
            if vim.step == Step::Kept {
                vim.step = Step::Open;
            }
            if commands {
                self.sel.end = self.sel.start;
            }
        }
    }

    /// The text is another one. Shown at another place, it is another note: normal mode. Read again, it keeps the
    /// mode, or the next words typed would be commands.
    pub(super) fn vim_loaded(&mut self, other: bool) {
        if self.vim_state().is_none() {
            return;
        }
        let vim = self.vim.as_mut().expect("it has a state");
        let mut state = vim.shared.state.borrow_mut();
        if other || state.mode() != Mode::Insert {
            state.reset();
            (vim.step, vim.said, vim.wait) = (Step::Closed, None, None);
        } else {
            state.cursor_moved();
            vim.step = Step::Open;
        }
    }

    /// The columns of a table were lined up around what is being typed.
    pub(super) fn vim_follow(&mut self, map: impl Fn(usize) -> usize) {
        if self.vim_state().is_some() {
            let vim = self.vim.as_ref().expect("it has a state");
            let base = vim.base;
            vim.shared.state.borrow_mut().follow(|at| map(at + base).saturating_sub(base));
        }
    }

    /// The pointer is about to move the cursor.
    pub(super) fn vim_click(&mut self, cx: &mut Context<Self>) {
        self.flush_vim(cx);
        if self.vim_state().is_some() {
            let vim = self.vim.as_mut().expect("it has a state");
            vim.said = None;
            let mut state = vim.shared.state.borrow_mut();
            state.cursor_moved();
            state.forget_command();
        }
    }

    /// The matches of the last search that are lit.
    #[cfg(test)]
    pub fn found_lit(&self) -> Vec<Range<usize>> {
        self.vim_lit(0..self.content.len())
    }

    /// A list of names or commands is open under the cursor.
    #[cfg(test)]
    pub fn completing(&self) -> bool {
        self.completion().is_some()
    }

    /// Where the character at byte `at` is drawn, its middle line.
    #[cfg(test)]
    pub fn glyph_at(&self, at: usize) -> Option<Point<Pixels>> {
        let row = &self.rows[self.row_at(at)?];
        Some(self.glyph(row, at - row.start).0 + point(px(0.), row.y))
    }
}
