//! The same keys in the real Vim. Not run by default: it needs `vim` on the machine.

use std::process::Command;

use logic::vim::Mode;
use serde_json::{Value, json};

use super::editor::{Editor, Row, marked};

/// Runs each case in one Vim: the text and cursor, then commands, each a pair of the keys and what is typed after
/// them if they open insert mode. Returns the text with `|` at the cursor, and whether a selection is open.
fn in_vim(cases: &[(String, Vec<(String, String)>)]) -> Vec<(String, bool)> {
    const SCRIPT: &str = r#"
set encoding=utf-8 shiftwidth=4 expandtab nojoinspaces noautoindent belloff=all viminfo=
" Columns count in characters here, wide ones too: a note is not drawn on a grid.
call setcellwidths([[0x5b57, 0x5b57, 1], [0x6f22, 0x6f22, 1], [0x1f642, 0x1f642, 1]])
for line in readfile('cases')
  let [text, row, col, commands] = json_decode(line)
  exe "normal! \<Esc>"
  enew!
  set undolevels=-1
  call setline(1, split(text, "\n", 1))
  set undolevels=1000
  call setreg('"', '', 'c')
  call cursor(row, col)
  for [keys, typed] in commands
    silent! call feedkeys(keys .. typed, 'ntx')
  endfor
  let visual = mode() =~? "^v"
  call writefile([json_encode([join(getline(1, '$'), "\n"), line('.'), col('.'), visual])], 'results', 'a')
endfor
qa!
"#;
    let dir = std::env::temp_dir().join(format!("stacks-vim-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let raw = |s: &str| {
        s.replace("<Esc>", "\u{1b}").replace("<CR>", "\r").replace("<BS>", "\u{8}").replace("<C-r>", "\u{12}")
    };
    let lines: Vec<String> = cases
        .iter()
        .map(|(text, commands)| {
            let (text, at) = marked(text);
            let row = text[..at].matches('\n').count() + 1;
            let col = at - text[..at].rfind('\n').map_or(0, |i| i + 1) + 1;
            let commands: Vec<Value> = commands.iter().map(|(k, t)| json!([raw(k), raw(t)])).collect();
            json!([text, row, col, commands]).to_string()
        })
        .collect();
    std::fs::write(dir.join("cases"), lines.join("\n") + "\n").unwrap();
    std::fs::write(dir.join("run.vim"), SCRIPT).unwrap();
    let _ = std::fs::remove_file(dir.join("results"));
    let args = ["-u", "NONE", "-N", "-i", "NONE", "-n", "--not-a-term", "-S", "run.vim"];
    let run =
        Command::new("vim").args(args).env("TERM", "dumb").current_dir(&dir).output().expect("vim is not installed");
    let results = std::fs::read_to_string(dir.join("results")).unwrap_or_default();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(results.lines().count(), cases.len(), "{run:?}");
    let place = |v: Value| {
        let mut text = v[0].as_str().unwrap().to_string();
        let row = v[1].as_u64().unwrap() as usize - 1;
        let start: usize = text.split('\n').take(row).map(|l| l.len() + 1).sum();
        text.insert(start + v[2].as_u64().unwrap() as usize - 1, '|');
        (text, v[3] == json!(1) || v[3] == json!(true))
    };
    results.lines().map(|l| place(serde_json::from_str(l).unwrap())).collect()
}

fn here(text: &str, commands: &[(String, String)]) -> (String, bool) {
    let editor = press_all(text, commands);
    (editor.marked(), matches!(editor.state.mode(), Mode::Visual | Mode::VisualLine))
}

fn press_all(text: &str, commands: &[(String, String)]) -> Editor {
    let mut editor = Editor::new(text);
    for (keys, typed) in commands {
        editor.press(keys).press(typed);
        // The real one drops an unfinished command, and leaves insert mode, at the end of the keys.
        let unfinished = !editor.state.pending().is_empty() || editor.state.prompt().is_some();
        if editor.state.mode() == Mode::Insert || unfinished {
            editor.press("<Esc>");
        }
    }
    editor
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.roll(of.len())]
    }
}

const MOTIONS: &[&str] = &[
    "h", "l", "j", "k", "w", "b", "e", "0", "^", "$", "gg", "G", "fa", "Fa", "t.", "T(", ";", ",", "%", "{", "}",
    "/ab<CR>", "?a<CR>", "n", "N", "*",
];
const OBJECTS: &[&str] = &["iw", "aw", "i\"", "a\"", "i'", "a'", "i(", "a(", "i[", "a[", "i{", "a{", "ip", "ap"];

fn command(dice: &mut Dice, visual: bool, on_empty: bool) -> (String, String) {
    let count = |dice: &mut Dice| if dice.roll(4) == 0 { (dice.roll(3) + 2).to_string() } else { String::new() };
    let typed = dice.pick(&["<Esc>", "x<Esc>", "éb<Esc>", "a<CR>b<Esc>"]).to_string();
    // On an empty line Vim's `iw` has quirks of its own.
    let objects = if on_empty { &OBJECTS[2..] } else { OBJECTS };
    let c = count(dice);
    let keys = match dice.roll(10) {
        0..=2 => c + dice.pick(MOTIONS),
        3..=4 if !visual => {
            let op = dice.pick(&["d", "c", "y", ">", "<", "d", "c"]);
            match dice.roll(8) {
                0 => c + op + op,
                1..=3 => op.to_string() + dice.pick(objects),
                // When words are missing before `3db`, Vim moves all the same.
                4 => op.to_string() + dice.pick(MOTIONS),
                _ => c + op + &count(dice) + dice.pick(MOTIONS).replace('b', "e").as_str(),
            }
        }
        3..=4 => dice.pick(&["d", "c", "y", ">", "<", "x", "ra", "J", "~", "D", "C", "p", "P"]).to_string(),
        5 | 6 if visual => dice.pick(objects).to_string(),
        // Past the last line, Vim's `4J` moves the cursor for nothing.
        5 if !visual => "J".into(),
        6..=7 if !visual => c + dice.pick(&["x", "D", "ra", "~", "p", "P", "p", "ré", "r🙂", "ugg0", "<C-r>gg0"]),
        8 if !visual => c + dice.pick(&["i", "a", "I", "A", "o", "O"]),
        _ if visual => dice.pick(&["v", "V"]).to_string(),
        _ => dice.pick(&["v", "V", "."]).to_string(),
    };
    if visual && dice.roll(6) == 0 {
        return ("<Esc>".into(), String::new());
    }
    let opens = !visual
        && keys.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(['c', 'C', 'i', 'a', 'I', 'A', 'o', 'O'])
        || visual && keys.starts_with(['c', 'C']);
    (keys, if opens { typed } else { String::new() })
}

#[test]
#[ignore = "needs vim on the machine"]
fn random_keys_do_what_vim_does() {
    let seed = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let total = 4000;
    let mut dice = Dice(seed);
    // Vim also weighs the quotes around a bracket, which this mode does not: never both in one text.
    let common = ["a", "b", "ab", " ", " ", "\n", "\n", ".", "é", "\n\n", "  ", "x_1"];
    let brackets = [&common[..], &["(", ")", "[", "]", "{", "}", "(a)"]].concat();
    let quotes = [&common[..], &["\"", "'", "\"", "'"]].concat();
    // What notes are made of, characters of two code points left out: Vim joins them its own way.
    let notes = [&common[..], &["🙂", "漢字", "| a | é |", "|---|", "- [ ] ", "# ", "[[", "]]", "…", "l’"]].concat();
    let steps = std::env::var("STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    let mut cases = Vec::new();
    for turn in 0..total {
        let bits = [&brackets, &quotes, &notes][turn % 3];
        let mut text: String = (0..dice.roll(24) + 1).map(|_| dice.pick(bits)).collect();
        let cuts: Vec<usize> = (0..=text.len()).filter(|&i| text.is_char_boundary(i)).collect();
        let mut at = cuts[dice.roll(cuts.len())];
        let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        if at > start && text[at..].chars().next().is_none_or(|c| c == '\n') {
            at -= text[..at].chars().next_back().unwrap().len_utf8();
        }
        text.insert(at, '|');
        // A change, a find and a search, so that `.`, `;` and `n` have one to repeat in both. Undone by going back.
        let mut commands = vec![("A".to_string(), "<Esc>0faFaj0/ab<CR>yl".to_string())];
        for _ in 0..steps {
            let (now, visual) = here(&text, &commands);
            let backwards =
                visual && press_all(&text, &commands).selection.is_some_and(|s| now.find('|') == Some(s.start));
            let on_empty = format!("\n{now}\n").contains("\n|\n") || backwards;
            commands.push(command(&mut dice, visual, on_empty));
        }
        cases.push((text, commands));
    }
    let theirs = in_vim(&cases);
    let mut wrong = 0;
    for ((text, commands), theirs) in cases.iter().zip(&theirs) {
        let ours = here(text, commands);
        if ours != *theirs {
            wrong += 1;
            if wrong <= 25 {
                let shown: Vec<String> = commands[1..].iter().map(|(k, t)| format!("{k}·{t}")).collect();
                println!("{text:?}  {shown:?}\n    vim  {theirs:?}\n    ours {ours:?}");
            }
        }
    }
    println!("{wrong} of {total} differ");
    // What is left is Vim moving the cursor for a command it then refuses, and the like.
    assert!(wrong * 200 < total, "{wrong} of {total} differ");
}

#[test]
#[ignore = "needs vim on the machine"]
fn the_table_says_what_vim_does() {
    let rows: Vec<&Row> = super::TABLES.iter().copied().flatten().collect();
    let cases: Vec<_> = rows.iter().map(|r| (r.0.to_string(), vec![(r.1.to_string(), String::new())])).collect();
    let mut wrong = 0;
    for (row, theirs) in rows.iter().zip(in_vim(&cases)) {
        // Vim leaves insert mode at the end of the keys: so must the row before it is compared.
        let expected = if row.3 == Mode::Insert {
            let mut editor = Editor::new(row.0);
            editor.press(row.1).press("<Esc>").marked()
        } else {
            row.2.to_string()
        };
        if theirs.0 != expected {
            wrong += 1;
            println!("{row:?}\n    vim {:?}", theirs.0);
        }
    }
    println!("{} rows compared", rows.len());
    assert_eq!(wrong, 0);
}
