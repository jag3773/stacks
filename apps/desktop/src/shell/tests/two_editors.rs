use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

const SAVES: usize = 400;

#[gpui::test]
fn what_another_editor_saves_during_a_save_is_kept(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "two-editors");
    let path = root.join("Plan.md");
    fs::write(&path, "0\n\nmiddle\n\nend\n").unwrap();
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
    cx.run_until_parked();
    let done = AtomicBool::new(false);
    let (lost, rounds) = std::thread::scope(|threads| {
        let other = threads.spawn(|| {
            let staged = root.join("other.tmp");
            let kept = |n: &str| {
                let copies = fs::read_dir(&*root).unwrap().flatten().map(|e| e.path());
                let notes = copies.filter(|p| p.extension().is_some_and(|e| e == "md"));
                notes.filter_map(|p| fs::read_to_string(p).ok()).any(|text| text.lines().next() == Some(n))
            };
            let mut lost = Vec::new();
            for n in (1..=SAVES).map(|n| n.to_string()) {
                let text = fs::read_to_string(&path).unwrap();
                let rest = text.split_once('\n').unwrap().1;
                fs::write(&staged, format!("{n}\n{rest}")).unwrap();
                fs::rename(&staged, &path).unwrap();
                std::thread::sleep(Duration::from_micros(700));
                let end = Instant::now() + Duration::from_secs(5);
                while !kept(&n) {
                    if Instant::now() > end {
                        lost.push(n);
                        break;
                    }
                    std::thread::yield_now();
                }
            }
            done.store(true, Ordering::Relaxed);
            lost
        });
        let mut rounds = 0;
        while !done.load(Ordering::Relaxed) {
            rounds += 1;
            shell.update(cx, |s, cx| {
                s.pane().editor.update(cx, |e, cx| {
                    let at = e.text().len() - 1;
                    e.set_view(at, 0., cx);
                });
            });
            cx.simulate_input("x");
            shell.update(cx, |s, cx| s.flush_one(cx));
        }
        (other.join().unwrap(), rounds)
    });
    assert!(rounds > 10, "the app saved {rounds} times");
    assert!(lost.is_empty(), "{} of {SAVES} lost, {rounds} saves of the app: {lost:?}", lost.len());
}
