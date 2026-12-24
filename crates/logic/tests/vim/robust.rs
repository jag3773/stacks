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

/// `cargo nextest run -p logic --test vim --cargo-profile release --run-ignored all timing`: 1,000 keys in 5,000
/// lines, 2 ms each at most.
#[test]
#[ignore = "a timing, for a quiet machine"]
fn timing_of_a_thousand_keys_in_five_thousand_lines() {
    let line = "- une ligne (avec \"des mots\") et [[un lien]], assez longue pour compter\n";
    let mut text = line.repeat(5000);
    let mut cursor = text.len() / 2;
    let mut state = VimState::new();
    let script = "jjkwwbe$0^fe;,%}{ci(neuf\u{1b}.dwP.>>uJ~vawywVjd*nN/lien\nGgg2500GyypviwpDx";
    let (mut worst, mut total, mut slowest) = (Duration::ZERO, Duration::ZERO, ' ');
    let mut count = 0;
    for c in script.chars().cycle().take(1000) {
        let key = match c {
            '\u{1b}' => Key::named(KeyCode::Escape),
            '\n' => Key::named(KeyCode::Enter),
            c => Key::char(c),
        };
        let start = Instant::now();
        let ops = feed(&mut state, &key, &StrText { text: &text, cursor });
        let took = start.elapsed();
        (total, count) = (total + took, count + 1);
        if took > worst {
            (worst, slowest) = (took, c);
        }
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
    println!("{count} keys: {:?} on average, {worst:?} at worst ({slowest:?})", total / count);
    assert!(worst < Duration::from_millis(2), "{slowest:?} took {worst:?}");
}
