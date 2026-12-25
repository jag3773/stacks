//! Normal and visual mode: from the characters typed to a motion, a change or a mode.

use super::motions::{self, Find, From, Motion};
use super::objects::Object;
use super::operators::{Change, Operator, Place, Target, perform};
use super::read::{TextRead, column, rest};
use super::search::{Search, word_here};
use super::state::{MOST, Pending, Prefix, Prompt, Repeat, VimState};
use super::{EditOp, Key, KeyCode, Mode};

/// Why a key did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// The command cannot run here: `h` at the start of a line.
    Failed,
    /// No such command.
    Unknown,
}

pub(super) type Outcome = Result<Vec<EditOp>, Stop>;

impl VimState {
    /// A key of normal or visual mode, or of the line typed after `:`, `/` or `?`.
    pub(super) fn command_key(&mut self, key: &Key, text: &dyn TextRead) -> Outcome {
        if self.prompt.is_some() {
            return self.prompt_key(key, text);
        }
        // The note may have changed since the last key: first of all, both ends of a selection stand on characters.
        self.place(text);
        let takes_any = matches!(self.pending.prefix, Some(Prefix::Fill | Prefix::Find { .. }));
        let c = match key.code {
            KeyCode::Char('r') if key.ctrl && !key.cmd && !key.alt && self.mode == Mode::Normal => {
                let count = std::mem::take(&mut self.pending).total().unwrap_or(1);
                return Ok(vec![EditOp::Redo; count.min(1000)]);
            }
            _ if key.ctrl || key.cmd || key.alt => {
                self.pending = Pending::default();
                return Ok(vec![EditOp::Pass(*key)]);
            }
            KeyCode::Char(c) => c,
            KeyCode::Enter if takes_any => '\n',
            KeyCode::Tab if takes_any => '\t',
            KeyCode::Escape => {
                let whole = std::mem::take(&mut self.pending).prefix.is_none();
                return Ok(if whole && self.is_visual() { self.leave_visual(self.head, text) } else { Vec::new() });
            }
            // Typing in the text is for insert mode; moving by the arrows is the editor's.
            KeyCode::Enter | KeyCode::Tab | KeyCode::Backspace | KeyCode::Delete => return Err(Stop::Unknown),
            // The editor would drop the selection or the operator: there the arrows are motions.
            _ if self.is_visual() || self.pending.operator.is_some() => match key.code {
                KeyCode::Left => 'h',
                KeyCode::Right => 'l',
                KeyCode::Up => 'k',
                KeyCode::Down => 'j',
                KeyCode::Home => return self.motion(Motion::LineStart, text),
                KeyCode::End => '$',
                _ => return Err(Stop::Unknown),
            },
            _ => {
                self.pending = Pending::default();
                return Ok(vec![EditOp::Pass(*key)]);
            }
        };
        self.pending.shown.push(c);
        match self.pending.prefix.take() {
            Some(prefix) => self.after_prefix(prefix, c, text),
            None => self.character(c, text),
        }
    }

    fn after_prefix(&mut self, prefix: Prefix, c: char, text: &dyn TextRead) -> Outcome {
        match prefix {
            Prefix::Go if c == 'g' => self.motion(Motion::FirstLine, text),
            Prefix::Go if matches!(c, 'j' | 'k') => self.displayed_line(c == 'j', text),
            Prefix::Go => Err(Stop::Unknown),
            Prefix::Find { forward, till } => {
                let find = Find { target: c, forward, till };
                self.find = Some(find);
                self.motion(Motion::Find(find, false), text)
            }
            Prefix::Fill if self.is_visual() => self.operator(Operator::Fill(c), text),
            Prefix::Fill => self.change(Change::Fill(c), text),
            Prefix::Object { around } => self.object(Object::named(c).ok_or(Stop::Unknown)?, around, text),
            Prefix::Register => {
                self.pending.clipboard = match c {
                    '+' | '*' => true,
                    '"' => false,
                    _ => return Err(Stop::Unknown),
                };
                Ok(Vec::new())
            }
        }
    }

    fn character(&mut self, c: char, text: &dyn TextRead) -> Outcome {
        if let Some(digit) = c.to_digit(10).filter(|&d| d > 0 || self.pending.count.is_some()) {
            let count = self.pending.count.unwrap_or(0) * 10 + digit as usize;
            self.pending.count = Some(count.min(MOST));
            return Ok(Vec::new());
        }
        let free = !self.is_visual() && self.pending.operator.is_none();
        let prefix = match c {
            'g' => Some(Prefix::Go),
            'f' | 'F' | 't' | 'T' => Some(Prefix::Find { forward: c.is_lowercase(), till: matches!(c, 't' | 'T') }),
            'i' | 'a' if !free => Some(Prefix::Object { around: c == 'a' }),
            'r' if self.pending.operator.is_none() => Some(Prefix::Fill),
            '"' if self.pending.operator.is_none() => Some(Prefix::Register),
            _ => None,
        };
        if prefix.is_some() {
            self.pending.prefix = prefix;
            return Ok(Vec::new());
        }
        let motion = match c {
            'h' => Motion::Left,
            'l' => Motion::Right,
            'j' => Motion::Down,
            'k' => Motion::Up,
            'w' => Motion::WordNext,
            'b' => Motion::WordBack,
            'e' => Motion::WordEnd,
            '0' => Motion::LineStart,
            '^' => Motion::FirstMark,
            '$' => Motion::LineEnd,
            'G' => Motion::LastLine,
            '%' => Motion::Pair,
            '{' => Motion::ParagraphBack,
            '}' => Motion::ParagraphNext,
            ';' => Motion::Find(self.find.ok_or(Stop::Failed)?, true),
            ',' => {
                let find = self.find.ok_or(Stop::Failed)?;
                Motion::Find(Find { forward: !find.forward, ..find }, true)
            }
            'n' | 'N' => {
                let search = self.search.as_ref().ok_or(Stop::Failed)?;
                let search = if c == 'n' { search.clone() } else { search.reversed() };
                return self.search(search, text);
            }
            '*' => return self.search_word(text),
            '/' | '?' | ':' if c != ':' || self.pending.operator.is_none() => {
                self.prompt = Some(Prompt { lead: c, text: String::new() });
                return Ok(Vec::new());
            }
            _ => return self.act(c, text),
        };
        self.motion(motion, text)
    }

    /// The characters that change the text or the mode.
    fn act(&mut self, c: char, text: &dyn TextRead) -> Outcome {
        let operator = match c {
            'd' => Some(Operator::Delete),
            'c' => Some(Operator::Change),
            'y' => Some(Operator::Yank),
            '>' => Some(Operator::Indent),
            '<' => Some(Operator::Outdent),
            _ => None,
        };
        if self.is_visual() {
            return self.act_visual(c, operator, text);
        }
        if let Some((waiting, _)) = self.pending.operator {
            return if operator == Some(waiting) {
                self.change(Change::Operate(waiting, Target::Lines), text)
            } else {
                Err(Stop::Unknown)
            };
        }
        if let Some(operator) = operator {
            self.pending.operator = Some((operator, self.pending.count.take()));
            return Ok(Vec::new());
        }
        let change = match c {
            'i' => Change::Insert(Place::Before),
            'a' => Change::Insert(Place::After),
            'I' => Change::Insert(Place::FirstMark),
            'A' => Change::Insert(Place::LineEnd),
            'o' => Change::Insert(Place::Below),
            'O' => Change::Insert(Place::Above),
            'x' => Change::Operate(Operator::Delete, Target::Motion(Motion::Right)),
            'D' => Change::Operate(Operator::Delete, Target::Motion(Motion::LineEnd)),
            'C' => Change::Operate(Operator::Change, Target::Motion(Motion::LineEnd)),
            'J' => Change::Join,
            '~' => Change::Toggle,
            'p' | 'P' => Change::Put { before: c == 'P' },
            '.' => return self.repeat(text),
            'u' => {
                let count = std::mem::take(&mut self.pending).total().unwrap_or(1);
                return Ok(vec![EditOp::Undo; count.min(1000)]);
            }
            'v' | 'V' => return Ok(self.turn_visual(if c == 'v' { Mode::Visual } else { Mode::VisualLine }, text)),
            _ => return Err(Stop::Unknown),
        };
        self.change(change, text)
    }

    pub(super) fn from<'a>(&self, text: &'a dyn TextRead, at: usize, count: Option<usize>) -> From<'a> {
        let goal = self.goal.filter(|g| g.0 == at).map(|g| g.1);
        From { text, at, count, operator: false, past: self.is_visual(), goal }
    }

    pub(super) fn motion(&mut self, motion: Motion, text: &dyn TextRead) -> Outcome {
        if let Some((operator, _)) = self.pending.operator {
            return self.change(Change::Operate(operator, Target::Motion(motion)), text);
        }
        let count = std::mem::take(&mut self.pending).total();
        let at = self.place(text);
        let from = self.from(text, at, count);
        let (to, _) = motions::go(&motion, from).ok_or(Stop::Failed)?;
        let to = if self.is_visual() { to } else { rest(text, to) };
        self.goal = match motion {
            Motion::Up | Motion::Down => Some((to, from.goal.unwrap_or_else(|| column(text, at)))),
            Motion::LineEnd => Some((to, usize::MAX)),
            _ => None,
        };
        if self.is_visual() {
            self.head = to;
            return Ok(vec![self.selection(text)]);
        }
        Ok(vec![EditOp::MoveCursor(to)])
    }

    /// `n`, `N` or a new search: the matches light up, then the cursor goes to one.
    pub(super) fn search(&mut self, search: Search, text: &dyn TextRead) -> Outcome {
        let (pattern, forward) = (search.pattern.clone(), search.forward);
        self.light_up(pattern, forward, Motion::Search(search), text)
    }

    fn search_word(&mut self, text: &dyn TextRead) -> Outcome {
        let at = self.place(text);
        let (_, search) = word_here(text, at).ok_or(Stop::Failed)?;
        self.search = Some(search.clone());
        self.light_up(search.pattern, true, Motion::SearchWord, text)
    }

    fn light_up(&mut self, pattern: String, forward: bool, motion: Motion, text: &dyn TextRead) -> Outcome {
        let mut ops = vec![EditOp::Search { pattern, forward }];
        match self.motion(motion, text) {
            Ok(more) => ops.extend(more),
            // Nothing found: the editor still learns the pattern, and can say so.
            Err(_) => self.pending = Pending::default(),
        }
        Ok(ops)
    }

    /// Runs a change at the cursor and remembers it for `.`.
    pub(super) fn change(&mut self, change: Change, text: &dyn TextRead) -> Outcome {
        let at = self.place(text);
        self.change_at(change, at, text)
    }

    pub(super) fn change_at(&mut self, change: Change, at: usize, text: &dyn TextRead) -> Outcome {
        let pending = std::mem::take(&mut self.pending);
        let count = pending.total();
        let done = perform(&change, self.from(text, at, count), self.read_register(pending.clipboard));
        // `.` tries again a put that had nothing to put, as in Vim.
        let counts = done.is_some() || matches!(change, Change::Put { .. });
        if counts && !matches!(change, Change::Operate(Operator::Yank, _)) {
            self.last = Some(Repeat { change, count, clipboard: pending.clipboard, inserted: String::new() });
        }
        let done = done.ok_or(Stop::Failed)?;
        Ok(self.apply(done, pending.clipboard, text))
    }
}
