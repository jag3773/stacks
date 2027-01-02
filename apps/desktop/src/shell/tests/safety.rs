use super::*;
use gpui::Entity;
use logic::search::Swap;

type Cx = gpui::VisualTestContext;

fn save(cx: &mut Cx) {
    cx.executor().advance_clock(SAVED);
    cx.run_until_parked();
}

fn list(shell: &Entity<Shell>, root: &Path, files: &[(&str, &str)], cx: &mut Cx) {
    for (name, text) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
}

fn open(shell: &Entity<Shell>, path: &Path, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| s.open_from_nav(path, window, cx));
    cx.run_until_parked();
}

fn type_after(shell: &Entity<Shell>, needle: &str, typed: &str, cx: &mut Cx) {
    shell.update(cx, |s, cx| {
        s.pane().editor.update(cx, |e, cx| {
            let at = e.text().find(needle).unwrap() + needle.len();
            e.set_view(at, 0., cx);
        })
    });
    cx.simulate_input(typed);
}

fn read(root: &Path, name: &str) -> String {
    fs::read_to_string(root.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn state(dir: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    let mut all = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            all.extend(state(&path));
        } else {
            all.push((path.clone(), fs::read(&path).unwrap(), entry.metadata().unwrap().modified().unwrap()));
        }
    }
    all.sort();
    all
}

#[gpui::test]
fn session_writes_nothing_under_dot_obsidian(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "obsidian");
    let files = [
        (".obsidian/app.json", "{}"),
        (".obsidian/plugins/zebra/data.json", "{\"zebra\": \"[[Plan]]\"}"),
        (".obsidian/snippets/Plan.md", "zebra [[Plan]]"),
        ("Plan.md", "---\ncafé: open\n---\n# Plan\n\na zebra\n"),
        ("Zoë.md", "# Zoë\n\n[[Plan]] zebra\n"),
        ("Alone.md", "---\r\ntags: [a]\r\n---\r\nNo title,  two spaces  \r\n\r\nend"),
    ];
    list(&shell, &root, &files, cx);
    let (hidden, alone) = (state(&root.join(".obsidian")), fs::read(root.join("Alone.md")).unwrap());
    open(&shell, &root.join("Plan.md"), cx);
    type_after(&shell, "a zebra", " typed", cx);
    save(cx);
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Rename, Some(root.join("Plan.md")), window, cx));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Project");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Zoë.md"), "# Zoë\n\n[[Project]] zebra\n");
    fs::create_dir(root.join("Filed")).unwrap();
    shell.update(cx, |s, cx| s.move_into(&root.join("Project.md"), &root.join("Filed"), cx));
    cx.run_until_parked();
    open(&shell, &root.join("Alone.md"), cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_listing(root.join("Filed"), window, cx);
        s.list_write(root.join("Filed/Project.md"), "café".into(), window, cx);
    });
    cx.run_until_parked();
    cx.simulate_input("s");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Filed/Project.md"), "---\ncafé: opens\n---\n# Project\n\na zebra typed\n");
    let swap = Swap { query: "zebra".into(), with: "okapi".into(), options: Default::default() };
    shell.update_in(cx, |s, window, cx| s.replace_in_vault(swap, window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Zoë.md"), "# Zoë\n\n[[Project]] okapi\n");
    shell.update(cx, |s, cx| s.undo_swap(cx));
    cx.run_until_parked();
    shell.update(cx, |s, cx| {
        s.set_icon(root.join("Alone.md"), Some("star"), cx);
        s.trash(&root, &root.join("Zoë.md"), cx);
    });
    watch(cx);
    assert_eq!(state(&root.join(".obsidian")), hidden);
    assert_eq!(fs::read(root.join("Alone.md")).unwrap(), alone, "a note nobody edited keeps every byte");
}

#[gpui::test]
fn outside_change_merges_or_keeps_both(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "outside");
    list(&shell, &root, &[("Plan.md", "# Plan\n\none\n\ntwo\n")], cx);
    let path = root.join("Plan.md");
    open(&shell, &path, cx);
    type_after(&shell, "one", " here", cx);
    fs::write(&path, "# Plan\n\none\n\ntwo there\n").unwrap();
    save(cx);
    assert_eq!(read(&root, "Plan.md"), "# Plan\n\none here\n\ntwo there\n");
    type_after(&shell, "one here", " !", cx);
    fs::write(&path, "# Plan\n\none elsewhere\n\ntwo there\n").unwrap();
    save(cx);
    assert_eq!(read(&root, "Plan.md"), "# Plan\n\none here !\n\ntwo there\n");
    let copy = format!("Plan (conflict {}).md", date_name(today()));
    assert_eq!(read(&root, &copy), "# Plan\n\none elsewhere\n\ntwo there\n");
}

#[gpui::test]
fn an_outside_change_that_cannot_be_read_is_not_overwritten(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "outside-unreadable");
    list(&shell, &root, &[("Plan.md", "# Plan\n\none\n")], cx);
    let path = root.join("Plan.md");
    open(&shell, &path, cx);
    type_after(&shell, "one", " here", cx);
    let latin = b"# Plan\n\ncaf\xe9\n";
    fs::write(&path, latin).unwrap();
    save(cx);
    assert_eq!(fs::read(&path).unwrap(), latin);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "can no longer be read")));
    let waiting = |s: &Shell, cx: &App| (s.pane().dirty, s.pane().editor.read(cx).text().to_string());
    assert_eq!(shell.read_with(cx, |s, cx| waiting(s, cx)), (true, "# Plan\n\none here\n".into()));
    assert!(!shell.update_in(cx, |s, window, cx| s.may_close_window(window, cx)));
    fs::rename(&path, root.join("Elsewhere.md")).unwrap();
    shell.update(cx, |s, cx| s.flush(cx));
    assert_eq!(read(&root, "Plan.md"), "# Plan\n\none here\n");
    assert_eq!(fs::read(root.join("Elsewhere.md")).unwrap(), latin);
}

#[gpui::test]
fn a_note_that_is_not_text_is_said_and_left_alone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "not-text");
    let latin = b"# caf\xe9\n";
    fs::write(root.join("Latin.md"), latin).unwrap();
    list(&shell, &root, &[("Plan.md", "# Plan\n\ntext\n")], cx);
    let kind = std::io::ErrorKind::InvalidData;
    assert_eq!(shell.read_with(cx, |s, _| s.unreadable.clone()), [(root.join("Latin.md"), kind)]);
    open(&shell, &root.join("Latin.md"), cx);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "not text")));
    cx.simulate_input("typed");
    save(cx);
    watch(cx);
    assert_eq!(fs::read(root.join("Latin.md")).unwrap(), latin);
    shell.update_in(cx, |s, window, cx| s.open_health(window, cx));
    cx.run_until_parked();
    let empty = |f: &logic::health::Finding| matches!(f, logic::health::Finding::Empty { .. });
    assert!(!shell.read_with(cx, |s, _| s.health_found().unwrap().iter().any(empty)));
    fs::write(root.join("Latin.md"), "# café\n").unwrap();
    watch(cx);
    assert!(shell.read_with(cx, |s, _| s.unreadable.is_empty()));
}

#[gpui::test]
fn a_file_follows_its_title_only_when_asked_and_if_it_did(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "titles");
    let files =
        [("Plan.md", "# Plan\n\ntext\n"), ("2031.md", "# Other\n\ntext\n"), ("Linked.md", "[[Plan]] [[2031]]\n")];
    list(&shell, &root, &files, cx);
    let names = |root: &Path| {
        let all = fs::read_dir(root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
        let mut all: Vec<String> = all.filter(|n| n.ends_with(".md")).collect();
        all.sort();
        all
    };
    let retitle = |from: &str, name: &str, cx: &mut Cx| {
        open(&shell, &root.join(name), cx);
        type_after(&shell, from, " B", cx);
        save(cx);
        assert!(root.join(name).exists(), "not while it is typed");
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    };
    retitle("# Plan", "Plan.md", cx);
    retitle("# Other", "2031.md", cx);
    assert_eq!(names(&root), ["2031.md", "Linked.md", "Plan.md"]);
    fs::write(root.join("Plan.md"), "# Plan\n\ntext\n").unwrap();
    watch(cx);
    shell.update(cx, |s, _| s.prefs.rename = "on".into());
    retitle("# Other B", "2031.md", cx);
    retitle("# Plan", "Plan.md", cx);
    assert_eq!(names(&root), ["2031.md", "Linked.md", "Plan B.md"]);
    assert_eq!(read(&root, "Linked.md"), "[[Plan B]] [[2031]]\n");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("Plan B.md")));
    type_after(&shell, "text", " again", cx);
    save(cx);
    assert_eq!(read(&root, "Plan B.md"), "# Plan B\n\ntext again\n");
    assert!(!root.join("Plan.md").exists());
}

#[gpui::test]
fn a_heading_half_typed_rewrites_no_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "headings");
    let files = [("Plan.md", "# Plan\n\n## Part\n\ntext\n"), ("Linked.md", "[[Plan#Part]]\n")];
    list(&shell, &root, &files, cx);
    open(&shell, &root.join("Plan.md"), cx);
    for letters in [" o", "f", " end"] {
        type_after(&shell, if letters == " o" { "Part" } else { "Part o" }, "", cx);
        cx.simulate_input(letters);
        save(cx);
        assert_eq!(read(&root, "Linked.md"), "[[Plan#Part]]\n", "after {letters:?}");
    }
    let heading = read(&root, "Plan.md").lines().nth(2).unwrap().trim_start_matches("## ").to_string();
    cx.simulate_keystrokes("down down");
    cx.run_until_parked();
    assert_eq!(read(&root, "Linked.md"), format!("[[Plan#{heading}]]\n"));
}

#[gpui::test]
fn a_note_changed_since_the_count_is_not_replaced(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "replace");
    list(&shell, &root, &[("One.md", "one zebra\n"), ("Two.md", "two zebras\n")], cx);
    let swap = Swap { query: "zebra".into(), with: "okapi".into(), options: Default::default() };
    shell.update_in(cx, |s, window, cx| s.replace_in_vault(swap, window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()), "the count is shown first");
    fs::write(root.join("One.md"), "one zebra, written elsewhere meanwhile\n").unwrap();
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "One.md"), "one zebra, written elsewhere meanwhile\n");
    assert_eq!(read(&root, "Two.md"), "two okapis\n");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "changed since, left as they are: 1")));
    fs::write(root.join("Two.md"), "two okapis more\n").unwrap();
    shell.update(cx, |s, cx| s.undo_swap(cx));
    cx.run_until_parked();
    assert_eq!(read(&root, "Two.md"), "two okapis more\n");
}

#[gpui::test]
fn the_home_folder_is_neither_synced_nor_packed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "home");
    let home = root.join(".config");
    fs::write(home.join("key"), "private").unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(home.clone(), window, cx));
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| s.git_sync(window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "home folder")));
    assert!(!home.join(".git").exists() && shell.read_with(cx, |s, _| s.palette.is_none()));
    shell.update(cx, |s, cx| {
        s.toasts.clear();
        s.backup_to(root.to_path_buf(), cx);
    });
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "home folder")));
}

#[cfg(unix)]
#[gpui::test]
fn the_commands_of_a_git_folder_wait_for_the_user(cx: &mut TestAppContext) {
    use crate::views::library::ask::Ask;
    let (root, shell, cx, _config) = start(cx, "git-orders");
    let (server, vault) = (root.join("srv.git"), root.join("received"));
    let git = |dir: &Path, args: &[&str]| {
        fs::create_dir_all(dir).unwrap();
        assert!(std::process::Command::new("git").current_dir(dir).args(args).status().unwrap().success(), "{args:?}");
    };
    fs::create_dir_all(&vault).unwrap();
    git(&server, &["init", "-q", "--bare", "-b", "main"]);
    fs::write(vault.join("A.md"), "a\n").unwrap();
    platform::git::connect(&vault, server.to_str().unwrap()).unwrap();
    let ran = root.join("ran");
    git(&vault, &["config", "core.fsmonitor", &format!("touch '{}'; false", ran.display())]);
    fs::write(vault.join("A.md"), "b\n").unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(vault.clone(), window, cx));
    cx.run_until_parked();
    let asked = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_some());
    let sync = |cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.git_sync(window, cx));
        cx.run_until_parked();
    };
    sync(cx);
    assert!(asked(cx) && !ran.exists());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!asked(cx) && !ran.exists());
    sync(cx);
    assert!(asked(cx));
    super::library::press_button(2, cx);
    cx.run_until_parked();
    assert!(ran.exists() && shell.read_with(cx, |s, _| s.told(Tone::Done, "Synced")));
    sync(cx);
    assert!(!asked(cx) && shell.read_with(cx, |s, _| s.told(Tone::Done, "Already up to date")));
    git(&vault, &["config", "core.sshCommand", "other"]);
    sync(cx);
    assert!(asked(cx));
}

#[gpui::test]
fn a_refused_cell_says_why(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "cell");
    let broken = "---\nstate: [open\n---\ntext\n";
    list(&shell, &root, &[("List/Plan.md", broken)], cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_listing(root.join("List"), window, cx);
        s.list_write(root.join("List/Plan.md"), "state".into(), window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("closed");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "List/Plan.md"), broken);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "Not rewritten \"Plan\"")));
}
