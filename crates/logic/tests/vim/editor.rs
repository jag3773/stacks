//! The smallest editor that keeps the contract of `logic::vim`: it types, undoes, selects and holds a clipboard.

use std::ops::Range;

use logic::vim::{EditOp, Key, KeyCode, Mode, StrText, VimState, feed, parse_vimrc, rest, timeout};

/// A text with `|` at the cursor, the keys, the text and cursor after them, and the mode.
pub type Row = (&'static str, &'static str, &'static str, Mode);

pub const N: Mode = Mode::Normal;
pub const I: Mode = Mode::Insert;
pub const V: Mode = Mode::Visual;
pub const L: Mode = Mode::VisualLine;

/// Checks every row and tells all the wrong ones at once.
pub fn check(rows: &[Row]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let mut editor = Editor::new(row.0);
            let got = editor.press(row.1).marked();
            let mode = editor.state.mode();
            (got != row.2 || mode != row.3).then(|| format!("{row:?}\n    got {got:?} {mode:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub cursor: usize,
    pub state: VimState,
    /// The mode the operations led to.
    pub mode: Mode,
    pub selection: Option<Range<usize>>,
    pub clipboard: String,
    /// An insertion began and nothing changed yet.
    fresh_insertion: bool,
    /// The searches and `:` commands asked for.
    pub asked: Vec<String>,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
}

/// Splits `a|b` into the text `ab` and the cursor 1.
pub fn marked(s: &str) -> (String, usize) {
    let at = s.find('|').expect("a | marks the cursor");
    (s.replacen('|', "", 1), at)
}

/// The keys of `dw<Esc>`.
pub fn keys(s: &str) -> Vec<Key> {
    let names = [
        ("<Esc>", Key::named(KeyCode::Escape)),
        ("<CR>", Key::named(KeyCode::Enter)),
        ("<BS>", Key::named(KeyCode::Backspace)),
        ("<Left>", Key::named(KeyCode::Left)),
        ("<C-r>", Key::ctrl('r')),
    ];
    let mut out = Vec::new();
    let mut s = s;
    while let Some(c) = s.chars().next() {
        let named = names.iter().find(|(name, _)| s.starts_with(name));
        out.push(named.map_or(Key::char(c), |n| n.1));
        s = &s[named.map_or(c.len_utf8(), |n| n.0.len())..];
    }
    out
}

impl Editor {
    pub fn new(marked_text: &str) -> Editor {
        let (text, cursor) = marked(marked_text);
        Editor { text, cursor, ..Editor::default() }
    }

    pub fn with_vimrc(marked_text: &str, rc: &str) -> Editor {
        let mut editor = Editor::new(marked_text);
        let rc = parse_vimrc(rc);
        assert_eq!(rc.warnings, Vec::<String>::new());
        editor.state.configure(&rc);
        editor
    }

    pub fn press(&mut self, s: &str) -> &mut Editor {
        for key in keys(s) {
            self.key(&key);
        }
        self
    }

    pub fn key(&mut self, key: &Key) -> Vec<EditOp> {
        if self.state.wants_clipboard(key) {
            self.state.set_clipboard(&self.clipboard);
        }
        let ops = feed(&mut self.state, key, &StrText { text: &self.text, cursor: self.cursor });
        self.apply(&ops);
        ops
    }

    pub fn wait(&mut self) {
        let ops = timeout(&mut self.state, &StrText { text: &self.text, cursor: self.cursor });
        self.apply(&ops);
    }

    /// The text with `|` at the cursor.
    pub fn marked(&self) -> String {
        let mut s = self.text.clone();
        s.insert(self.state.head().unwrap_or(self.cursor), '|');
        s
    }

    fn apply(&mut self, ops: &[EditOp]) {
        let before = (self.text.clone(), self.cursor);
        // The change that opened an insertion and what was typed in it are one step.
        let joined = self.mode == Mode::Insert && !self.fresh_insertion;
        self.fresh_insertion = false;
        for op in ops {
            match op {
                EditOp::MoveCursor(at) => (self.cursor, self.selection) = (*at, None),
                EditOp::Select(range) => self.selection = Some(range.clone()),
                EditOp::Replace { range, with } => self.text.replace_range(range.clone(), with),
                EditOp::SetMode(mode) => {
                    self.mode = *mode;
                    self.fresh_insertion = *mode == Mode::Insert && self.text == before.0;
                }
                EditOp::Undo => self.go_back(false),
                EditOp::Redo => self.go_back(true),
                EditOp::Yank { text, .. } => self.clipboard = text.clone(),
                EditOp::Search { pattern, forward } => {
                    self.asked.push(format!("{}{pattern}", if *forward { '/' } else { '?' }))
                }
                EditOp::Command(command) => self.asked.push(format!(":{command}")),
                EditOp::Pass(key) => self.handle(key),
            }
        }
        assert!(self.text.is_char_boundary(self.cursor));
        assert_eq!(self.mode, self.state.mode());
        if self.text != before.0 && !ops.iter().any(|op| matches!(op, EditOp::Undo | EditOp::Redo)) {
            if !joined {
                self.undo.push(before);
            }
            self.redo.clear();
        }
    }

    fn go_back(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some((text, cursor)) = from.pop() {
            to.push((std::mem::replace(&mut self.text, text), self.cursor));
            self.cursor = rest(&StrText { text: &self.text, cursor }, cursor);
        }
    }

    /// A key the state left to the editor.
    fn handle(&mut self, key: &Key) {
        let before = self.text[..self.cursor].chars().next_back().map_or(0, char::len_utf8);
        let typed = match key.code {
            _ if key.cmd || key.ctrl => return,
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Enter => "\n".into(),
            KeyCode::Tab => "\t".into(),
            KeyCode::Backspace => {
                self.cursor -= before;
                self.text.replace_range(self.cursor..self.cursor + before, "");
                return;
            }
            KeyCode::Left => {
                self.cursor -= before;
                return;
            }
            _ => return,
        };
        assert_eq!(self.mode, Mode::Insert);
        self.text.insert_str(self.cursor, &typed);
        self.cursor += typed.len();
    }
}
