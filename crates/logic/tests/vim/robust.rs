//! Any key on any text: no panic, a cursor on a character. And how long a key takes.

use std::time::{Duration, Instant};

use logic::vim::{EditOp, Key, KeyCode, Mode, StrText, VimState, feed, parse_vimrc, rest};

use super::editor::Editor;

fn dice(seed: &mut u64, n: usize) -> usize {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*seed >> 33) as usize % n
}

#[test]
fn any_keys_on_any_text() {
    let bits =
        ["a", "é", "e\u{301}", " ", "\n", "\r\n", "\r", "👨‍👩‍👧", "🇫🇷", "漢", "(", "}", "\"", "\\", "\t", "-", "\u{200d}"];
    let typed: Vec<char> = "iaIAoOvVhjklwbe0^$gGfFtT;,%{}dcy><xDCrJ~pPu./?nN*\"+'([1239 é:qw".chars().collect();
    let mut seed = 7;
    for round in 0..400 {
        let text: String = (0..dice(&mut seed, 30)).map(|_| bits[dice(&mut seed, bits.len())]).collect();
        let mut e = Editor::new(&format!("|{text}"));
        if round % 3 == 0 {
            e.state.configure(&parse_vimrc("nmap a xp\nimap é <Esc>\nvmap w ed\nnmap gg GP\nset clipboard=unnamed"));
        }
        for _ in 0..60 {
            let key = match dice(&mut seed, 12) {
                0 | 1 => Key::named(KeyCode::Escape),
                2 => Key::named(KeyCode::Enter),
                3 => Key::ctrl('r'),
                _ => Key::char(typed[dice(&mut seed, typed.len())]),
            };
            e.key(&key);
            if e.state.mode() == Mode::Normal {
                let t = StrText { text: &e.text, cursor: e.cursor };
                assert_eq!(rest(&t, e.cursor), e.cursor, "{:?} after {key:?}", e.marked());
            }
            if e.text.len() > 20_000 {
                break;
            }
            // The note may be reloaded under the state at any time.
            if dice(&mut seed, 40) == 0 {
                (e.text, e.cursor) = ("é\n漢".into(), 0);
            }
        }
    }
}

const TIMED: &str = "jjkwwbe$0^fe;,%}{ci(neuf\u{1b}.dwP.>>uJ~vawywVjd*nN/lien\nGgg2500GyypviwpDx";

/// A thousand keys in 5,000 lines, and the time each took.
fn thousand_keys() -> Vec<(char, Duration)> {
    let line = "- une ligne (avec \"des mots\") et [[un lien]], assez longue pour compter\n";
    let mut text = line.repeat(5000);
    let mut cursor = text.len() / 2;
    let mut state = VimState::new();
    let mut times = Vec::new();
    for c in TIMED.chars().cycle().take(1000) {
        let key = match c {
            '\u{1b}' => Key::named(KeyCode::Escape),
            '\n' => Key::named(KeyCode::Enter),
            c => Key::char(c),
        };
        let start = Instant::now();
        let ops = feed(&mut state, &key, &StrText { text: &text, cursor });
        times.push((c, start.elapsed()));
        for op in ops {
            match op {
                EditOp::MoveCursor(at) => cursor = at,
                EditOp::Replace { range, with } => text.replace_range(range, &with),
                EditOp::Pass(Key { code: KeyCode::Char(c), .. }) => {
                    text.insert(cursor, c);
                    cursor += c.len_utf8();
                }
                _ => {}
            }
        }
    }
    times
}

/// `cargo nextest run -p logic --test vim --cargo-profile release --run-ignored all timing`: 2 ms a key at most.
#[test]
#[ignore = "a timing, for a release build"]
fn timing_of_a_thousand_keys_in_five_thousand_lines() {
    // The best of five goes for each key: the machine may be busy with something else.
    let runs: Vec<_> = (0..5).map(|_| thousand_keys()).collect();
    let best = (0..1000).filter_map(|i| runs.iter().map(|r| r[i]).min_by_key(|t| t.1));
    let (slowest, worst) = best.max_by_key(|t| t.1).unwrap();
    let total: Duration = runs[0].iter().map(|t| t.1).sum();
    println!("{:?} a key on average, {worst:?} at worst ({slowest:?})", total / 1000);
    assert!(worst < Duration::from_millis(2), "{slowest:?} took {worst:?}");
}
