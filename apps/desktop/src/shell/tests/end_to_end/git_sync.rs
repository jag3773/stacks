use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let lab = root.join("sync");
    let (server, here, there) = (lab.join("remote.git"), lab.join("here"), lab.join("elsewhere"));
    fs::create_dir_all(&server).unwrap();
    fs::create_dir_all(&here).unwrap();
    let git = |dir: &Path, args: &[&str]| {
        assert!(
            std::process::Command::new("git").current_dir(dir).args(args).output().unwrap().status.success(),
            "{args:?}"
        )
    };
    git(&server, &["init", "-q", "--bare", "-b", "main"]);
    let url = server.to_str().unwrap().to_string();
    fs::write(here.join("Notebook.md"), "# Notebook\n\none\ntwo\n").unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(here.clone(), window, cx));
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.open_note(&here.join("Notebook.md"), cx));
    cx.simulate_keystrokes("secondary-shift-s");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()), "the address is asked for");
    cx.simulate_keystrokes("escape");
    shell.update(cx, |s, cx| s.git_connect(url.clone(), cx));
    cx.run_until_parked();
    assert!(
        shell.read_with(cx, |s, _| s.told(Tone::Done, "Vault connected")),
        "{:?}",
        shell.read_with(cx, |s, _| s.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>())
    );
    git::clone(&url, &there).unwrap();
    let other = |write: &dyn Fn()| {
        git::fetch(&there).unwrap();
        git::merge(&there, "2026-10-09", "elsewhere").unwrap();
        write();
        git::save(&there).unwrap();
        git::fetch(&there).unwrap();
        git::merge(&there, "2026-10-09", "elsewhere").unwrap();
        assert_eq!(git::push(&there), Ok(git::Pushed::Done));
    };
    other(&|| {
        fs::write(there.join("There's more.md"), "# There's more\n").unwrap();
        fs::write(there.join("Notebook.md"), "# Notebook\n\none\ntwo\nthree\n").unwrap();
    });
    cx.simulate_keystrokes("secondary-home down down");
    cx.simulate_input("café");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-shift-s");
    cx.run_until_parked();
    assert!(
        shell.read_with(cx, |s, _| s.told(Tone::Done, "1 sent") && s.told(Tone::Done, "2 received")),
        "{:?}",
        shell.read_with(cx, |s, _| s.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>())
    );
    assert_eq!(text(cx), "# Notebook\n\ncafé\none\ntwo\nthree\n");
    assert!(shell.read_with(cx, |s, _| s.notes.iter().any(|note| note.name == "There's more")));
    cx.simulate_keystrokes("secondary-shift-s");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "up to date")));
    other(&|| fs::write(there.join("Notebook.md"), "# Notebook\n\ncafé\nONE (elsewhere)\ntwo\nthree\n").unwrap());
    cx.simulate_keystrokes("secondary-home down down down end");
    cx.simulate_input(" (here)");
    cx.simulate_keystrokes("secondary-shift-s");
    cx.run_until_parked();
    assert_eq!(text(cx), "# Notebook\n\ncafé\none (here)\ntwo\nthree\n");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "conflict")));
    let copy = fs::read_dir(&here)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("Notebook (conflict "))
        .unwrap();
    assert_eq!(fs::read_to_string(&copy).unwrap(), "# Notebook\n\ncafé\nONE (elsewhere)\ntwo\nthree\n");
    assert!(shell.read_with(cx, |s, _| s.notes.iter().any(|note| note.path == copy)), "the copy is in the vault");
    other(&|| ());
    assert_eq!(fs::read_to_string(there.join("Notebook.md")).unwrap(), "# Notebook\n\ncafé\none (here)\ntwo\nthree\n");
    assert!(there.join(copy.file_name().unwrap()).is_file());
    git(&here, &["remote", "set-url", "origin", lab.join("nowhere.git").to_str().unwrap()]);
    cx.simulate_input("!");
    cx.simulate_keystrokes("secondary-shift-s");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "Sync failed")));
    assert_eq!(text(cx), "# Notebook\n\ncafé\none (here)!\ntwo\nthree\n");
    assert!(!shell.read_with(cx, |s, _| s.syncing));
    let shelf = lab.join("clones");
    fs::create_dir_all(&shelf).unwrap();
    shell.update_in(cx, |s, window, cx| s.clone_to(url.clone(), shelf.clone(), window, cx));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.vault.clone()), Some(shelf.join("remote")));
    assert!(shelf.join("remote/There's more.md").is_file());
}
