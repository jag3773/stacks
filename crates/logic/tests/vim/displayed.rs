//! `gj` and `gk`, and what the editor tells the state of what the user did without Vim.

use logic::vim::{EditOp, Key, Mode, StrText, TextRead, VimState, feed, parse_vimrc};

use super::editor::{Editor, N, V, check};

/// A page of five characters: a line longer than that goes on under itself.
struct Page<'a>(StrText<'a>);

impl TextRead for Page<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn slice(&self, range: std::ops::Range<usize>) -> String {
        self.0.slice(range)
    }
    fn cursor(&self) -> usize {
        self.0.cursor
    }
    fn byte(&self, at: usize) -> u8 {
        self.0.byte(at)
    }
    fn lays_out(&self) -> bool {
        true
    }
    fn displayed(&self, at: usize, down: bool, aim: Option<usize>) -> Option<(usize, usize)> {
        let mut starts = Vec::new();
        for (i, _) in self.0.text.char_indices() {
            if (i - self.line_start(i)).is_multiple_of(5) {
                starts.push(i);
            }
        }
        let here = starts.partition_point(|&s| s <= at) - 1;
        let there = if down { here + 1 } else { here.checked_sub(1)? };
        let start = *starts.get(there)?;
        let aim = aim.unwrap_or(at - starts[here]);
        Some(((start + aim).min(self.line_break(start)), aim))
    }
}

/// Where the keys lead from `cursor`, and the state then.
fn run(text: &str, mut cursor: usize, state: &mut VimState, keys: &str) -> usize {
    for c in keys.chars() {
        for op in feed(state, &Key::char(c), &Page(StrText { text, cursor })) {
            if let EditOp::MoveCursor(to) = op {
                cursor = to;
            }
        }
    }
    state.head().unwrap_or(cursor)
}

#[test]
fn gj_and_gk_go_by_displayed_line() {
    // abcde / fgh / xy / 12345 / 6
    let text = "abcdefgh\nxy\n123456";
    let go = |from, keys| run(text, from, &mut VimState::new(), keys);
    assert_eq!((go(3, "gj"), go(3, "gjgj"), go(3, "gjgjgj"), go(3, "3gj")), (7, 10, 15, 15));
    assert_eq!((go(3, "9gj"), go(7, "gk"), go(3, "gk"), go(15, "gk")), (17, 2, 3, 10));
    // In visual mode the selection grows; after an operator, whole lines.
    let mut state = VimState::new();
    assert_eq!((run(text, 1, &mut state, "vgj"), state.mode()), (6, Mode::Visual));
    let mut state = VimState::new();
    let page = Page(StrText { text, cursor: 1 });
    let ops: Vec<EditOp> = "dgj".chars().flat_map(|c| feed(&mut state, &Key::char(c), &page)).collect();
    assert!(ops.contains(&EditOp::Replace { range: 0..12, with: String::new() }), "{ops:?}");
}

#[test]
fn without_a_page_they_go_line_by_line() {
    check(&[("a|bc\nde", "gj", "abc\nd|e", N), ("abc\nd|e", "gk", "a|bc\nde", N), ("|a\nb\nc", "dgj", "|c", N)]);
    let rc = parse_vimrc("nmap j gj\nnmap k gk\nnoremap <Down> gj");
    assert_eq!((rc.mappings.len(), rc.warnings.len()), (3, 0));
    let mut state = VimState::new();
    state.configure(&rc);
    assert_eq!(run("abcdefgh", 1, &mut state, "j"), 6);
}

#[test]
fn arrows_and_the_other_end_in_a_selection() {
    check(&[("a|bcd", "v<Left>", "|abcd", V), ("ab|cd", "d<Left>", "a|cd", N), ("a|bcd", "vlohd", "|d", N)]);
}

#[test]
fn a_selection_made_with_the_pointer_is_a_visual_one() {
    let mut e = Editor::new("|un deux trois");
    let text = e.text.clone();
    e.state.select(3..7, false, &StrText { text: &text, cursor: 7 });
    assert_eq!((e.state.mode(), e.state.head(), e.state.backwards()), (V, Some(6), false));
    e.mode = V;
    e.press("d");
    assert_eq!(e.marked(), "un | trois");
    e.state.select(0..2, true, &StrText { text: "un  trois", cursor: 0 });
    assert_eq!((e.state.head(), e.state.backwards()), (Some(0), true));
}

#[test]
fn typing_is_repeated_when_the_editor_moved_it() {
    let mut e = Editor::new("|x");
    e.press("iab");
    // The editor put two spaces before the word.
    e.text.insert_str(0, "  ");
    e.cursor += 2;
    e.state.follow(|at| at + 2);
    e.press("c<Esc>.");
    assert_eq!((e.text.as_str(), e.state.mode()), ("  ababccx", N));
    // A click elsewhere: only what is typed after it is repeated.
    let mut e = Editor::new("|x yz");
    e.press("iab");
    e.cursor = 4;
    e.state.cursor_moved();
    e.press("c<Esc>.");
    assert_eq!((e.text.as_str(), e.state.mode()), ("abx ccyz", N));
}
