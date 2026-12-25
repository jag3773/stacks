//! What reading Markdown costs, by hand: `cargo nextest run -p logic --release --run-ignored only markdown_cost
//! --no-capture`. "one line" is what the editor does for each line it lays out again after a keystroke.

use std::{hint::black_box, time::Instant};

use logic::{embed, markdown as md};

const LINES: usize = 5000;

/// The best of ten goes, in microseconds: the others were slowed by something else.
fn timed(what: &str, mut work: impl FnMut()) {
    let best = (0..10)
        .map(|_| {
            let start = Instant::now();
            work();
            start.elapsed().as_secs_f64() * 1e6
        })
        .fold(f64::MAX, f64::min);
    println!("{what:.<44} {best:>10.1} us");
}

#[test]
#[ignore = "a measure, run by hand in release"]
fn markdown_cost() {
    // The same lines as `profile_typing` in the app.
    let plain: String = (0..LINES)
        .map(|j| format!("Ligne {j} avec **gras**, `code`, [[Note {}]] et #tag{} -> fin.\n", j % 2000, j % 12))
        .collect();
    // Every kind of line, a few of each.
    let mixed =
        "# Part\n\nText with [a page](https://x.org/a) and [a note](../b/note.md#Part).\n> quoted\n- [ ] a task\n\
                 | a | [[b\\|c]] |\n```rust\nlet a = 1;\n```\n$$\nx^2\n$$\nSome $x$ and %%hidden%% text, 100 % sure.\n\
                 ![[p.png|300]]\n"
            .repeat(LINES / 14);
    for (name, note) in [("plain", &plain), ("mixed", &mixed)] {
        let lines: Vec<&str> = note.lines().collect();
        println!("{name}: {} lines, {} kB", lines.len(), note.len() / 1000);
        let mut flags = vec![0; 1000];
        timed("one line, as laid out (mean of all, x 5000)", || {
            for line in &lines {
                let (_, marker) = md::classify(line, false);
                let flags = &mut flags[..line.len()];
                flags.fill(0);
                md::inline(line, marker, flags);
                black_box((md::math(line), md::callout(line), md::image(line), md::symbols(line, marker, flags)));
                black_box((embed::parse(line), md::tags(line, false)));
            }
        });
        timed("links of every line", || {
            lines.iter().for_each(|line| {
                black_box(md::links(line));
            })
        });
        timed("fences counted (each full layout)", || {
            black_box(md::count_fences_and_dollars(note));
        });
        timed("walk", || {
            black_box(md::walk(note).filter(md::Line::outside).count());
        });
        timed("headings", || {
            black_box(md::headings(note).len());
        });
        timed("index (each save)", || {
            black_box(md::index(note));
        });
        timed("relink", || {
            black_box(md::relink(note, "Note 7", "Other"));
        });
    }
}
