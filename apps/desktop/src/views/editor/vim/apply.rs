//! What `logic::vim` asks for, done through the editor's own ways of changing the text, moving and undoing.

use super::*;
use logic::vim::{EditOp, Key, KeyCode, matcher};

impl Editor {
    /// Runs the operations of one key: one step to undo. `inserting`: insert mode was on before it. False when the
    /// key itself is for the editor.
    pub(in crate::views::editor) fn carry_out(
        &mut self,
        ops: Vec<EditOp>,
        mut inserting: bool,
        key: Option<&Key>,
        live: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let base = self.vim.as_ref().map_or(0, |vim| vim.base);
        let (mut taken, from, last) = (true, self.cursor(), ops.len().saturating_sub(1));
        let mut moved = false;
        for (i, op) in ops.into_iter().enumerate() {
            match op {
                EditOp::Pass(_) if i == last && keys::passes(&op, key) => taken = false,
                EditOp::Pass(passed) => self.pass_key(passed, live, cx),
                EditOp::Replace { range, with } => {
                    self.more.clear();
                    self.splice(range.start + base..range.end + base, &with, cx);
                    moved = false;
                }
                EditOp::MoveCursor(to) => {
                    self.more.clear();
                    self.move_to(self.clamp(to + base), cx);
                    moved = true;
                }
                EditOp::Select(range) => {
                    let backwards = self.vim_state().is_some_and(|state| state.backwards());
                    self.more.clear();
                    self.move_to(self.clamp(range.end + base), cx);
                    (self.sel, self.reversed) = (self.clamp(range.start + base)..self.sel.end, backwards);
                }
                EditOp::SetMode(mode) => {
                    // What was typed is one step; what a mapping does after leaving insert mode is another.
                    if std::mem::take(&mut inserting)
                        && mode != Mode::Insert
                        && let Some(vim) = &mut self.vim
                    {
                        vim.step = Step::Open;
                    }
                    self.grid = None;
                }
                EditOp::Undo => self.undo(cx),
                EditOp::Redo => self.redo(cx),
                EditOp::Yank { text, .. } => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                EditOp::Search { pattern, .. } => {
                    // The search comes before the move to what it found.
                    let said = (i == last).then(|| format!("{}{pattern}", tr("Not found: ", "Introuvable : ")));
                    if let Some(vim) = &mut self.vim {
                        (vim.lit, vim.said) = (matcher(&pattern), said);
                    }
                }
                EditOp::Command(command) => self.run_command(&command, cx),
            }
        }
        if moved && self.vim_commands() && self.sel.is_empty() {
            let to = self.on_a_cell(from, self.cursor());
            if to != self.cursor() {
                self.move_to(to, cx);
            }
        }
        taken
    }

    fn run_command(&mut self, command: &str, cx: &mut Context<Self>) {
        match command {
            "w" => cx.emit(EditorEvent::Ex { save: true, close: false }),
            "q" => cx.emit(EditorEvent::Ex { save: false, close: true }),
            "wq" => cx.emit(EditorEvent::Ex { save: true, close: true }),
            "noh" => {
                if let Some(vim) = &mut self.vim {
                    vim.lit = None;
                }
            }
            other => {
                if let Some(vim) = &mut self.vim {
                    vim.said = Some(format!("{}{other}", tr("Unknown command: ", "Commande inconnue : ")));
                }
            }
        }
    }

    /// A key a mapping wrote, or one held in vain: a letter is typed, the rest goes through the window once the
    /// operations are done.
    // ponytail: with several such keys in one mapping, the operations between them run first. Queue them with the
    // operations if a vimrc needs it.
    fn pass_key(&mut self, key: Key, live: bool, cx: &mut Context<Self>) {
        match key.code {
            KeyCode::Char(c) if !key.ctrl && !key.alt && !key.cmd => {
                self.type_text(None, c.encode_utf8(&mut [0; 4]), cx)
            }
            _ if live => {
                if let Some(vim) = &mut self.vim {
                    vim.passed.push(key);
                }
            }
            _ => {}
        }
    }

    /// Sends the window the keys the operations left for it.
    pub(in crate::views::editor) fn pass_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys = self.vim.as_mut().map(|vim| std::mem::take(&mut vim.passed)).unwrap_or_default();
        if keys.is_empty() {
            return;
        }
        let editor = cx.entity();
        window.defer(cx, move |window, cx| {
            let passing = |on: bool, cx: &mut App| {
                editor.update(cx, |editor, _| editor.vim.iter_mut().for_each(|vim| vim.passing = on))
            };
            passing(true, cx);
            for key in &keys {
                window.dispatch_keystroke(keys::stroke(key), cx);
            }
            passing(false, cx);
        });
    }

    /// In a table the cursor stands on what a cell holds: not on the bars, nor on the dashes, which are not shown.
    fn on_a_cell(&self, from: usize, to: usize) -> usize {
        let Some(mut r) = self.row_at(to).filter(|&r| !self.stale() && self.rows[r].kind == Kind::Table) else {
            return to;
        };
        let forward = to >= from;
        let column = to - self.rows[r].start;
        let mut to = to;
        if self.rows[r].hidden() {
            let Some(next) = self.neighbour(r, forward).or_else(|| self.neighbour(r, !forward)) else { return to };
            r = next;
            to = self.clamp(self.rows[r].start + column.min(self.rows[r].len));
        }
        let line = self.line_range(to);
        let cells = md::cells(&self.content[line.clone()]);
        let at = to - line.start;
        // The last character of a cell, or the place of an empty one.
        let last = |cell: &Range<usize>| self.vim_rest(line.start + cell.end, line.start + cell.start);
        if cells.iter().any(|cell| (cell.start..cell.end.max(cell.start + 1)).contains(&at)) {
            return to;
        }
        let next = cells.iter().find(|cell| cell.start >= at).map(|cell| line.start + cell.start);
        let before = cells.iter().rev().find(|cell| cell.end <= at).map(last);
        if forward { next.or(before) } else { before.or(next) }.unwrap_or(to)
    }
}
