use super::*;
use crate::views::library::cite_suggest::Cite;

pub(in crate::shell::tests) fn source(root: &Path, key: &str, title: &str, author: &str, year: u32) {
    let text = format!("---\ncitekey: {key}\ntitle: {title}\nauthors:\n  - \"[[{author}]]\"\nyear: {year}\n---\n");
    write(root, &format!("References/{key}.md"), &text);
}

fn drafting<'a>(cx: &'a mut TestAppContext, name: &str, text: &str) -> (TempDir, Entity<Shell>, &'a mut Cx, Kept) {
    let (root, shell, cx, config) = start(cx, name);
    source(&root, "quist2020", "Quiet Harbours", "Ada Quist", 2020);
    source(&root, "quist2021", "Louder Harbours", "Ada Quist", 2021);
    source(&root, "vendel1998", "Winds", "Noë Vendel", 1998);
    write(&root, "Draft.md", text);
    pass(1000, cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Draft.md"), window, cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-end");
    settle(cx);
    (root, shell, cx, config)
}

type Kept = platform::config::Isolated;

fn text(shell: &Entity<Shell>, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string())
}

fn offered(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<String> {
    settle(cx);
    shell.read_with(cx, |s, cx| s.pane().editor.read(cx).completions())
}

#[gpui::test]
fn a_source_is_cited_as_one_writes(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = drafting(cx, "cite-write", "See");
    cx.simulate_input(" [@");
    assert_eq!(offered(&shell, cx).len(), 3, "all of them, before anything is typed");
    cx.simulate_input("harbours qui");
    assert_eq!(offered(&shell, cx), ["quist2021", "quist2020"], "any word, the newest first");
    cx.simulate_keystrokes("down enter");
    assert_eq!(text(&shell, cx), "See [@quist2020]");
    assert!(offered(&shell, cx).is_empty());
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(&shell, cx), "See [@harbours qui");
    cx.simulate_keystrokes("secondary-shift-z");
    assert_eq!(text(&shell, cx), "See [@quist2020]");
    cx.simulate_keystrokes("left");
    cx.simulate_input("; @vend");
    assert_eq!(offered(&shell, cx), ["vendel1998"]);
    cx.simulate_keystrokes("tab");
    assert_eq!(text(&shell, cx), "See [@quist2020; @vendel1998]");
    cx.simulate_input(" [@zzz");
    assert!(offered(&shell, cx).is_empty());
    cx.simulate_keystrokes("enter");
    assert_eq!(text(&shell, cx), "See [@quist2020; @vendel1998] [@zzz\n");
    cx.simulate_input("@tom");
    assert_eq!(offered(&shell, cx), ["date"]);
    cx.simulate_input(" [@qui");
    assert!(!offered(&shell, cx).is_empty());
    cx.simulate_keystrokes("escape");
    assert!(offered(&shell, cx).is_empty());
}

#[gpui::test]
fn the_settings_say_how_it_is_written(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = drafting(cx, "cite-settings", "| a | ");
    write(&root, "Other/quist2020.md", "other");
    settings(&root, r#"{"citeFormat": "both"}"#, cx);
    pass(1000, cx);
    cx.simulate_input("[@quist2020");
    assert_eq!(offered(&shell, cx), ["quist2020"]);
    cx.simulate_keystrokes("enter");
    let cited = "[@quist2020] [[References/quist2020\\|quist2020]]";
    assert_eq!(text(&shell, cx), format!("| a | {cited}"), "in a table, the bar of the link is not one of a cell");
    settings(&root, r#"{"citeFormat": "wikilink", "citeAskLocator": true}"#, cx);
    cx.simulate_input("\n\nSee [@vend");
    settle(cx);
    let before = text(&shell, cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(cx.debug_bounds("dialog-cite").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(text(&shell, cx), before);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_input("12-14");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(text(&shell, cx).ends_with("\n\nSee [[vendel1998]], pp. 12-14"), "{}", text(&shell, cx));
    cx.simulate_input(".");
    assert!(text(&shell, cx).ends_with("12-14."), "the keys are back in the note");
}

#[gpui::test]
fn no_source_is_offered_in_code_or_without_brackets(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = drafting(cx, "cite-code", "```\n\n```\n");
    cx.simulate_keystrokes("secondary-home down");
    cx.simulate_input("x[@qui");
    assert!(offered(&shell, cx).is_empty());
    cx.simulate_keystrokes("secondary-end");
    for typed in ["ada@quist", " [see](@qui", " [@qui, p", " [@quist2020]"] {
        cx.simulate_input(typed);
        assert!(offered(&shell, cx).is_empty(), "{typed}");
    }
}

#[gpui::test]
fn an_old_answer_is_not_offered(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = drafting(cx, "cite-late", "");
    let editor = shell.read_with(cx, |s, _| s.pane().editor.clone());
    cx.simulate_input("[@quist2020");
    settle(cx);
    let sources = |cx: &mut Cx| editor.read_with(cx, |e, _| e.completions());
    assert_eq!(sources(cx), ["quist2020"]);
    cx.simulate_keystrokes("backspace");
    editor.update(cx, |e, cx| {
        let old = crate::views::editor::Cited {
            query: "quist2020".into(),
            sources: Vec::new(),
            format: ::library::settings::CiteFormat::Pandoc,
            ask: false,
        };
        e.set_cited(old, cx);
        assert!(e.completions().is_empty());
    });
}

#[gpui::test]
fn it_works_in_the_insert_mode_of_vim(cx: &mut TestAppContext) {
    let mut w = super::super::vim::vim(cx, "cite-vim", "See\n");
    source(&w.root, "quist2020", "Quiet Harbours", "Ada Quist", 2020);
    pass(1000, w.cx);
    w.typed("A [@qui");
    w.settle();
    assert_eq!(offered(&w.shell, w.cx), ["quist2020"]);
    w.keys("enter");
    assert_eq!(w.text(), "See [@quist2020]\n");
    w.keys("escape u");
    assert_eq!(w.text(), "See\n");
    w.typed("i[@");
    w.keys("escape");
    assert!(offered(&w.shell, w.cx).is_empty());
}

#[gpui::test]
fn several_sources_are_cited_from_the_dialog(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = drafting(cx, "cite-dialog", "See ");
    settings(&root, r#"{"citeAskLocator": true}"#, cx);
    cx.simulate_keystrokes("secondary-alt-k");
    settle(cx);
    assert!(cx.debug_bounds("dialog-cite").is_some() && cx.debug_bounds("cite-source-2").is_some());
    cx.simulate_input("vendel");
    settle(cx);
    assert!(cx.debug_bounds("cite-source-1").is_none());
    cx.simulate_keystrokes("secondary-enter");
    settle(cx);
    assert!(cx.debug_bounds("cite-picked-0").is_some());
    cx.simulate_input("quist");
    settle(cx);
    cx.simulate_keystrokes("down enter");
    settle(cx);
    cx.simulate_input("3");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("chap. 2");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(text(&shell, cx), "See [@vendel1998, p. 3; @quist2020, chap. 2]");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(&shell, cx), "See ");
    cx.simulate_input("[@quist2021]");
    cx.simulate_keystrokes("left secondary-alt-k");
    cx.simulate_input("vendel");
    settle(cx);
    cx.simulate_keystrokes("enter enter");
    settle(cx);
    assert_eq!(text(&shell, cx), "See [@quist2021; @vendel1998]");
    cx.simulate_keystrokes("secondary-alt-k");
    cx.simulate_input("zzz");
    settle(cx);
    assert!(cx.debug_bounds("dialog-error").is_some());
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Cite>().is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(text(&shell, cx), "See [@quist2021; @vendel1998]");
}

#[gpui::test]
#[ignore = "a measure, run by hand in release"]
fn citing_in_a_large_vault(cx: &mut TestAppContext) {
    let root = TempDir::new("cite-large");
    let _config = isolated_config(&root);
    for n in 0..3000 {
        source(&root, &format!("quist{n}"), &format!("Quiet Harbours of the North {n}"), "Ada Quist", 1900 + n % 120);
    }
    for n in 0..18_000 {
        write(&root, &format!("Notes/{}/Note {n}.md", n % 50), "# A note\n\nSome text.\n");
    }
    cx.update(bind_keys);
    cx.update(init_fonts);
    let folder = root.to_path_buf();
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(folder), Vec::new(), window, cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Notes/1/Note 1.md"), window, cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-end");
    let mut typed = |what: &str, text: &str, expected: usize| {
        let start = Instant::now();
        cx.simulate_input(text);
        settle(cx);
        benches::within(what, start.elapsed(), benches::GESTURE);
        assert_eq!(offered(&shell, cx).len(), expected);
    };
    typed("the first letter", "[@", 8);
    typed("a letter more", "q", 8);
    typed("two words", "uist harbours 2999", 1);
}
