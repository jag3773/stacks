use regex::{Regex, RegexBuilder};
use unicode_segmentation::UnicodeSegmentation;

use super::command::{Outcome, Stop};
use super::read::{TextRead, line};
use super::state::{Pending, Prompt, VimState};
use super::words::class;
use super::{EditOp, Key, KeyCode};

pub fn matcher(pattern: &str) -> Option<Regex> {
    let build = |p: &str| RegexBuilder::new(p).multi_line(true).crlf(true).build().ok();
    build(pattern).or_else(|| build(&regex::escape(pattern)))
}

#[derive(Clone, Debug)]
pub(super) struct Search {
    pub pattern: String,
    regex: Regex,
    pub forward: bool,
}

impl Search {
    pub fn new(pattern: String, forward: bool) -> Option<Search> {
        Some(Search { regex: matcher(&pattern)?, pattern, forward })
    }

    pub fn reversed(&self) -> Search {
        Search { forward: !self.forward, ..self.clone() }
    }

    pub fn find(&self, text: &dyn TextRead, at: usize, count: usize) -> Option<usize> {
        let whole = text.slice(0..text.len());
        if self.forward && count == 1 {
            let next = whole[at..].chars().next().map_or(whole.len(), |c| at + c.len_utf8());
            if let Some(m) = self.regex.find_at(&whole, next) {
                return Some(m.start());
            }
        }
        let starts: Vec<usize> = self.regex.find_iter(&whole).map(|m| m.start()).collect();
        let n = starts.len();
        if n == 0 {
            return None;
        }
        let turn = (count - 1) % n;
        Some(if self.forward {
            starts[(starts.partition_point(|&s| s <= at) + turn) % n]
        } else {
            starts[(starts.partition_point(|&s| s < at) + n + n - 1 - turn) % n]
        })
    }
}

pub(super) fn word_here(text: &dyn TextRead, at: usize) -> Option<(usize, Search)> {
    let here = line(text, at);
    let body = here.body(text);
    let mut runs: Vec<(usize, usize, u32)> = Vec::new();
    for (i, cluster) in body.grapheme_indices(true) {
        let kind = class(cluster);
        match runs.last_mut() {
            Some(run) if run.2 == kind => run.1 = i + cluster.len(),
            _ => runs.push((i, i + cluster.len(), kind)),
        }
    }
    let from = at - here.start;
    let ahead = || runs.iter().filter(|r| r.1 > from);
    let &(start, end, kind) = ahead().find(|r| r.2 > 1).or_else(|| ahead().find(|r| r.2 == 1))?;
    let word = regex::escape(&body[start..end]);
    let pattern = if kind == 2 { format!(r"\<{word}\>") } else { word };
    Some((here.start + start, Search::new(pattern, true)?))
}

impl VimState {
    pub(super) fn prompt_key(&mut self, key: &Key, text: &dyn TextRead) -> Outcome {
        let Some(prompt) = &mut self.prompt else { return Err(Stop::Unknown) };
        match key.code {
            _ if key.cmd || key.ctrl || key.alt => return Ok(vec![EditOp::Pass(*key)]),
            KeyCode::Char(c) => prompt.text.push(c),
            KeyCode::Backspace if !prompt.text.is_empty() => {
                let end = prompt.text.grapheme_indices(true).next_back().map_or(0, |(i, _)| i);
                prompt.text.truncate(end);
            }
            KeyCode::Escape | KeyCode::Backspace => {
                self.prompt = None;
                self.pending = Pending::default();
            }
            KeyCode::Enter => return self.run_prompt(text),
            _ => {}
        }
        Ok(Vec::new())
    }

    fn run_prompt(&mut self, text: &dyn TextRead) -> Outcome {
        let Some(Prompt { lead, text: typed }) = self.prompt.take() else { return Err(Stop::Unknown) };
        if lead == ':' {
            self.pending = Pending::default();
            let mut ops = if self.is_visual() { self.leave_visual(self.head, text) } else { Vec::new() };
            let command = match typed.trim() {
                "" => return Ok(ops),
                "noh" | "nohl" | "nohlsearch" => "noh",
                other => other,
            };
            self.unknown |= !matches!(command, "w" | "q" | "wq" | "noh");
            ops.push(EditOp::Command(command.to_string()));
            return Ok(ops);
        }
        let pattern = match &self.search {
            Some(last) if typed.is_empty() => last.pattern.clone(),
            _ => typed,
        };
        if pattern.is_empty() {
            return Err(Stop::Failed);
        }
        let search = Search::new(pattern, lead == '/').ok_or(Stop::Failed)?;
        self.search = Some(search.clone());
        self.search(search, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vim::StrText;

    #[test]
    fn a_pattern_is_an_expression_or_else_plain_text() {
        assert!(matcher("a.c").unwrap().is_match("abc"));
        assert!(matcher("(").unwrap().is_match("f(x)"));
        assert!(matcher(r"\<élan\>").unwrap().is_match("an élan."));
        assert!(!matcher(r"\<élan\>").unwrap().is_match("élans"));
        assert!(matcher("end$").unwrap().is_match("the end\r\nafter"));
    }

    #[test]
    fn matches_go_round_both_ways() {
        let t = StrText { text: "a b a b a", cursor: 0 };
        let forward = Search::new("a".into(), true).unwrap();
        assert_eq!([1, 2, 3, 4].map(|n| forward.find(&t, 0, n)), [Some(4), Some(8), Some(0), Some(4)]);
        let back = forward.reversed();
        assert_eq!([1, 2, 3].map(|n| back.find(&t, 4, n)), [Some(0), Some(8), Some(4)]);
        assert_eq!(Search::new("z".into(), true).unwrap().find(&t, 0, 1), None);
    }
}
