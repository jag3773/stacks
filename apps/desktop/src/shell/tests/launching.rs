//! How long a vault takes to be usable: the first time, when every note is read, and the next ones, when the
//! index knows it. By hand, in release mode, like `benches.rs`.

use super::*;

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, to) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() { copy(&path, &to) } else { fs::copy(&path, &to).map(|_| ()).unwrap() }
    }
}

fn resident_mb() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = status.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|l| l.split_whitespace().next());
    kb.and_then(|kb| kb.parse::<u64>().ok()).unwrap_or(0) / 1024
}

/// `STACKS_VAULT=<folder> cargo nextest run -p stacks --release --run-ignored only --no-capture launching`: a copy
/// of the folder is opened three times. The disk is warm; the window is not drawn on a screen.
#[gpui::test]
#[ignore]
fn launching(cx: &mut TestAppContext) {
    let Some(from) = std::env::var_os("STACKS_VAULT") else {
        return println!("skipped: set STACKS_VAULT to run this measurement");
    };
    let root = TempDir::new("launching");
    copy(Path::new(&from), &root);
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let before = resident_mb();
    for launch in ["first", "second", "third"] {
        let start = Instant::now();
        let window = cx.add_window({
            let root = root.to_path_buf();
            |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
        });
        let shown = start.elapsed();
        let notes = |cx: &mut TestAppContext| window.read_with(cx, |s, _| s.notes.len()).unwrap();
        while notes(cx) == 0 && cx.executor().tick() {}
        let (listed, known) = (start.elapsed(), notes(cx));
        cx.run_until_parked();
        let current = start.elapsed();
        println!("{launch} launch: window {shown:?}, {known} notes listed {listed:?}, up to date {current:?}");
        assert!(known > 0 && listed < Duration::from_secs(60));
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        let mut timed = |what: &str, keys: &str, typed: &str| {
            let start = Instant::now();
            cx.simulate_keystrokes(keys);
            cx.simulate_input(typed);
            cx.run_until_parked();
            println!("  {what}: {:?}", start.elapsed());
        };
        timed("palette opened", "secondary-p", "");
        timed("palette closed", "escape", "");
        timed("palette opened again", "secondary-p", "");
        timed("a word of the text in the palette", "", "harbour");
        timed("the same in every note, in the panel", "escape secondary-shift-f", "harbour");
        let start = Instant::now();
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        println!("  nothing changed, looked at again: {:?}", start.elapsed());
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    println!("memory: {before} MB before, {} MB after", resident_mb());
}
