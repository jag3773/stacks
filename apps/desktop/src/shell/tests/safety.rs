//! What must never happen to the user's files: a write in `.obsidian`, a text lost to another program's, a file
//! renamed or rewritten that nobody asked for (docs/parity.md, the « D » findings).

use super::*;
use gpui::Entity;
use logic::search::Swap;

type Cx = gpui::VisualTestContext;

fn save(cx: &mut Cx) {
    cx.executor().advance_clock(SAVED);
    cx.run_until_parked();
}

/// A vault with these files, listed.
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

/// Types `typed` right after `needle` in the open note.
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

/// Every file under `dir` with its bytes and its date.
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
        (".obsidian/plugins/zèbre/data.json", "{\"zèbre\": \"[[Plan]]\"}"),
        (".obsidian/snippets/Plan.md", "zèbre [[Plan]]"),
        ("Plan.md", "---\nétat: ouvert\n---\n# Plan\n\nun zèbre\n"),
        ("Lié.md", "# Lié\n\n[[Plan]] zèbre\n"),
        ("Seule.md", "---\r\ntags: [a]\r\n---\r\nSans titre,  deux espaces  \r\n\r\nfin"),
    ];
    list(&shell, &root, &files, cx);
    let (hidden, alone) = (state(&root.join(".obsidian")), fs::read(root.join("Seule.md")).unwrap());
    // Typed, saved, renamed with its links, moved to a folder.
    open(&shell, &root.join("Plan.md"), cx);
    type_after(&shell, "un zèbre", " tapé", cx);
    save(cx);
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Rename, Some(root.join("Plan.md")), window, cx));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Projet");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Lié.md"), "# Lié\n\n[[Projet]] zèbre\n");
    fs::create_dir(root.join("Rangé")).unwrap();
    shell.update(cx, |s, cx| s.move_into(&root.join("Projet.md"), &root.join("Rangé"), cx));
    cx.run_until_parked();
    // A note opened and left, a cell of a list, a replacement in the whole vault, its undoing, the trash, an icon.
    open(&shell, &root.join("Seule.md"), cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_listing(root.join("Rangé"), window, cx);
        s.list_write(root.join("Rangé/Projet.md"), "état".into(), window, cx);
    });
    cx.run_until_parked();
    cx.simulate_input("s");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Rangé/Projet.md"), "---\nétat: ouverts\n---\n# Projet\n\nun zèbre tapé\n");
    let swap = Swap { query: "zèbre".into(), with: "okapi".into(), options: Default::default() };
    shell.update_in(cx, |s, window, cx| s.replace_in_vault(swap, window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Lié.md"), "# Lié\n\n[[Projet]] okapi\n");
    shell.update(cx, |s, cx| s.undo_swap(cx));
    cx.run_until_parked();
    shell.update(cx, |s, cx| {
        s.set_icon(root.join("Seule.md"), Some("star"), cx);
        s.trash(&root, &root.join("Lié.md"), cx);
    });
    watch(cx);
    assert_eq!(state(&root.join(".obsidian")), hidden);
    assert_eq!(fs::read(root.join("Seule.md")).unwrap(), alone, "a note nobody edited keeps every byte");
}

#[gpui::test]
fn outside_change_merges_or_keeps_both(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "outside");
    list(&shell, &root, &[("Plan.md", "# Plan\n\nune\n\ndeux\n")], cx);
    let path = root.join("Plan.md");
    open(&shell, &path, cx);
    // Two places: both changes are kept.
    type_after(&shell, "une", " ici", cx);
    fs::write(&path, "# Plan\n\nune\n\ndeux là\n").unwrap();
    save(cx);
    assert_eq!(read(&root, "Plan.md"), "# Plan\n\nune ici\n\ndeux là\n");
    // The same line: what was typed stays, the other version is beside it.
    type_after(&shell, "une ici", " !", cx);
    fs::write(&path, "# Plan\n\nune ailleurs\n\ndeux là\n").unwrap();
    save(cx);
    assert_eq!(read(&root, "Plan.md"), "# Plan\n\nune ici !\n\ndeux là\n");
    let copy = format!("Plan (conflict {}).md", date_name(today()));
    assert_eq!(read(&root, &copy), "# Plan\n\nune ailleurs\n\ndeux là\n");
}

/// D4.
#[gpui::test]
fn an_outside_change_that_cannot_be_read_is_not_overwritten(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "outside-unreadable");
    list(&shell, &root, &[("Plan.md", "# Plan\n\nune\n")], cx);
    let path = root.join("Plan.md");
    open(&shell, &path, cx);
    type_after(&shell, "une", " ici", cx);
    let latin = b"# Plan\n\n\xe9t\xe9\n";
    fs::write(&path, latin).unwrap();
    save(cx);
    assert_eq!(fs::read(&path).unwrap(), latin);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "n'est plus lisible")));
    // The text is still there, waiting; the window does not close on it.
    let waiting = |s: &Shell, cx: &App| (s.pane().dirty, s.pane().editor.read(cx).text().to_string());
    assert_eq!(shell.read_with(cx, |s, cx| waiting(s, cx)), (true, "# Plan\n\nune ici\n".into()));
    assert!(!shell.update_in(cx, |s, window, cx| s.may_close_window(window, cx)));
    // The other file moved away: the note is saved again.
    fs::rename(&path, root.join("Ailleurs.md")).unwrap();
    shell.update(cx, |s, cx| s.flush(cx));
    assert_eq!(read(&root, "Plan.md"), "# Plan\n\nune ici\n");
    assert_eq!(fs::read(root.join("Ailleurs.md")).unwrap(), latin);
}

/// A note that is not UTF-8 is listed with the reason, opens as nothing, and stays as it is.
#[gpui::test]
fn a_note_that_is_not_text_is_said_and_left_alone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "not-text");
    let latin = b"# \xe9t\xe9\n";
    fs::write(root.join("Latin.md"), latin).unwrap();
    list(&shell, &root, &[("Plan.md", "# Plan\n\ntexte\n")], cx);
    let kind = std::io::ErrorKind::InvalidData;
    assert_eq!(shell.read_with(cx, |s, _| s.unreadable.clone()), [(root.join("Latin.md"), kind)]);
    open(&shell, &root.join("Latin.md"), cx);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "pas du texte")));
    cx.simulate_input("tapé");
    save(cx);
    watch(cx);
    assert_eq!(fs::read(root.join("Latin.md")).unwrap(), latin);
    // Not an empty note for the health page either.
    shell.update_in(cx, |s, window, cx| s.open_health(window, cx));
    cx.run_until_parked();
    let empty = |f: &logic::health::Finding| matches!(f, logic::health::Finding::Empty { .. });
    assert!(!shell.read_with(cx, |s, _| s.health_found().unwrap().iter().any(empty)));
    // Written again as text: it is a note like another.
    fs::write(root.join("Latin.md"), "# été\n").unwrap();
    watch(cx);
    assert!(shell.read_with(cx, |s, _| s.unreadable.is_empty()));
}

/// D3.
#[gpui::test]
fn a_file_follows_its_title_only_when_asked_and_if_it_did(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "titles");
    let files =
        [("Plan.md", "# Plan\n\ntexte\n"), ("2031.md", "# Autre\n\ntexte\n"), ("Lié.md", "[[Plan]] [[2031]]\n")];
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
    // Off by default.
    retitle("# Plan", "Plan.md", cx);
    retitle("# Autre", "2031.md", cx);
    assert_eq!(names(&root), ["2031.md", "Lié.md", "Plan.md"]);
    fs::write(root.join("Plan.md"), "# Plan\n\ntexte\n").unwrap();
    watch(cx);
    // On: only the file that had its title for a name, and the links follow.
    shell.update(cx, |s, _| s.prefs.rename = "on".into());
    retitle("# Autre B", "2031.md", cx);
    retitle("# Plan", "Plan.md", cx);
    assert_eq!(names(&root), ["2031.md", "Lié.md", "Plan B.md"]);
    assert_eq!(read(&root, "Lié.md"), "[[Plan B]] [[2031]]\n");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("Plan B.md")));
    // Typing goes on in the renamed file.
    type_after(&shell, "texte", " encore", cx);
    save(cx);
    assert_eq!(read(&root, "Plan B.md"), "# Plan B\n\ntexte encore\n");
    assert!(!root.join("Plan.md").exists());
}

/// D7.
#[gpui::test]
fn a_heading_half_typed_rewrites_no_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "headings");
    let files = [("Plan.md", "# Plan\n\n## Partie\n\ntexte\n"), ("Lié.md", "[[Plan#Partie]]\n")];
    list(&shell, &root, &files, cx);
    open(&shell, &root.join("Plan.md"), cx);
    for letters in [" d", "e", " fin"] {
        type_after(&shell, if letters == " d" { "Partie" } else { "Partie d" }, "", cx);
        cx.simulate_input(letters);
        save(cx);
        assert_eq!(read(&root, "Lié.md"), "[[Plan#Partie]]\n", "after {letters:?}");
    }
    let heading = read(&root, "Plan.md").lines().nth(2).unwrap().trim_start_matches("## ").to_string();
    cx.simulate_keystrokes("down down");
    cx.run_until_parked();
    assert_eq!(read(&root, "Lié.md"), format!("[[Plan#{heading}]]\n"));
}

/// D5.
#[gpui::test]
fn a_note_changed_since_the_count_is_not_replaced(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "replace");
    list(&shell, &root, &[("Un.md", "un zèbre\n"), ("Deux.md", "deux zèbres\n")], cx);
    let swap = Swap { query: "zèbre".into(), with: "okapi".into(), options: Default::default() };
    shell.update_in(cx, |s, window, cx| s.replace_in_vault(swap, window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()), "the count is shown first");
    fs::write(root.join("Un.md"), "un zèbre, écrit ailleurs entre-temps\n").unwrap();
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Un.md"), "un zèbre, écrit ailleurs entre-temps\n");
    assert_eq!(read(&root, "Deux.md"), "deux okapis\n");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "modifiées depuis, laissées telles quelles : 1")));
    // The undoing leaves alone what was written since, too.
    fs::write(root.join("Deux.md"), "deux okapis de plus\n").unwrap();
    shell.update(cx, |s, cx| s.undo_swap(cx));
    cx.run_until_parked();
    assert_eq!(read(&root, "Deux.md"), "deux okapis de plus\n");
}

#[gpui::test]
fn the_home_folder_is_neither_synced_nor_packed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "home");
    let home = root.join(".config");
    fs::write(home.join("clé"), "privée").unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(home.clone(), window, cx));
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| s.git_sync(window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "dossier personnel")));
    assert!(!home.join(".git").exists() && shell.read_with(cx, |s, _| s.palette.is_none()));
    shell.update(cx, |s, cx| {
        s.toasts.clear();
        s.backup_to(root.to_path_buf(), cx);
    });
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "dossier personnel")));
}

/// A vault received with its `.git` folder may name any command: none runs before the user lets it.
#[cfg(unix)]
#[gpui::test]
fn the_commands_of_a_git_folder_wait_for_the_user(cx: &mut TestAppContext) {
    use crate::views::library::ask::Ask;
    let (root, shell, cx, _config) = start(cx, "git-orders");
    let (server, vault) = (root.join("srv.git"), root.join("reçu"));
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
    // Refused, it is asked again; allowed, the sync goes on and the next one asks nothing.
    sync(cx);
    assert!(asked(cx));
    super::library::press_button(2, cx);
    cx.run_until_parked();
    assert!(ran.exists() && shell.read_with(cx, |s, _| s.told(Tone::Done, "Synchronisé")));
    sync(cx);
    assert!(!asked(cx) && shell.read_with(cx, |s, _| s.told(Tone::Done, "Déjà à jour")));
    // Another command is another question.
    git(&vault, &["config", "core.sshCommand", "autre"]);
    sync(cx);
    assert!(asked(cx));
}

/// A cell whose key cannot be written without damaging the front matter says so.
#[gpui::test]
fn a_refused_cell_says_why(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "cell");
    let broken = "---\nétat: [ouvert\n---\ntexte\n";
    list(&shell, &root, &[("Liste/Plan.md", broken)], cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_listing(root.join("Liste"), window, cx);
        s.list_write(root.join("Liste/Plan.md"), "état".into(), window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("fermé");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&root, "Liste/Plan.md"), broken);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "Non réécrite « Plan »")));
}
