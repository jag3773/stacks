mod apply;
mod keys;
mod page;

use std::cell::{Ref, RefCell};

use super::*;
use gpui::{EntityId, Subscription, Task, WeakEntity};
use logic::vim::{Mode, VimState, Vimrc};

#[derive(Default)]
pub struct VimKeys {
    state: RefCell<VimState>,
    owner: RefCell<Option<WeakEntity<Editor>>>,
}

impl VimKeys {
    pub fn configure(&self, rc: &Vimrc) {
        self.state.borrow_mut().configure(rc);
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Step {
    #[default]
    Closed,
    Open,
    Kept,
}

pub(super) struct Vim {
    shared: Rc<VimKeys>,
    me: EntityId,
    _keys: Subscription,
    step: Step,
    left: Range<usize>,
    base: usize,
    lit: Option<regex::Regex>,
    said: Option<String>,
    wait: Option<Task<()>>,
    passing: bool,
    passed: Vec<logic::vim::Key>,
}

pub struct VimStatus {
    pub mode: &'static str,
    pub prompt: Option<String>,
    pub said: Option<String>,
    pub keys: String,
}

impl Editor {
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

    fn vim_state(&self) -> Option<Ref<'_, VimState>> {
        let vim = self.vim.as_ref()?;
        let mine = vim.shared.owner.borrow().as_ref().is_some_and(|owner| owner.entity_id() == vim.me);
        mine.then(|| vim.shared.state.borrow())
    }

    fn vim_mode(&self) -> Option<Mode> {
        self.vim.as_ref()?;
        Some(match self.vim_state().map_or(Mode::Normal, |state| state.mode()) {
            Mode::Normal if !self.sel.is_empty() => Mode::Visual,
            Mode::Visual | Mode::VisualLine if self.sel.is_empty() && !self.content.is_empty() => {
                if self.vim.as_ref().is_some_and(|vim| vim.left == self.sel) { Mode::Visual } else { Mode::Normal }
            }
            mode => mode,
        })
    }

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

    pub(super) fn vim_follow(&mut self, map: impl Fn(usize) -> usize) {
        if self.vim_state().is_some() {
            let vim = self.vim.as_ref().expect("it has a state");
            let base = vim.base;
            vim.shared.state.borrow_mut().follow(|at| map(at + base).saturating_sub(base));
        }
    }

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

    #[cfg(test)]
    pub fn found_lit(&self) -> Vec<Range<usize>> {
        self.vim_lit(0..self.content.len())
    }

    #[cfg(test)]
    pub fn completing(&self) -> bool {
        self.completion().is_some()
    }

    #[cfg(test)]
    pub fn glyph_at(&self, at: usize) -> Option<Point<Pixels>> {
        let row = &self.rows[self.row_at(at)?];
        Some(self.glyph(row, at - row.start).0 + point(px(0.), row.y))
    }
}
