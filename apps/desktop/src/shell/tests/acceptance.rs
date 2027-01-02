use std::collections::BTreeMap;

use super::{
    library::{Cx, ask, by_itself, crossref, write},
    *,
};
use crate::views::library::{add::Add, dialog::Step};
use ::library::{
    settings::PLUGIN_FOLDER,
    traits::{Http, HttpError, Request, Response},
};
use futures::future::BoxFuture;
use host::Shelf;

fn kept(vault: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let ours = vault.join(".stacks");
    files(vault).into_iter().filter(|f| !f.starts_with(&ours)).map(|f| (f.clone(), fs::read(f).unwrap())).collect()
}

#[gpui::test]
fn a_vault_only_looked_at_is_unchanged_and_comes_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "looked-at");
    let vault = root.join("Vault");
    let shown = [
        ("Data.csv", "a;b\r\n1;\"two\"\r\n"),
        ("Sources.base", "views:\n  - {type: cards, name: 'All', filters: year.isOdd()}\n"),
        ("Windows.md", "---\r\ntags: [a]\r\n---\r\nNo title,  two spaces  \r\n\r\nend"),
        ("Odd.md", "---\nz: 'one' # why\na: \"two\"\nlist: [ x,y ]\n---\n# Another title\n\n|a|b|\n|-|-|\n|1|2|\n"),
        ("References/quist2020.md", "---\ncitekey: quist2020\ntitle: Harbours\n---\n\n\n"),
        ("Last.md", "# Last\n\n- [ ] task [[Odd]]\n"),
    ];
    for (name, text) in shown {
        write(&vault, name, text);
    }
    write(&vault, &format!("{PLUGIN_FOLDER}/manifest.json"), "{}");
    write(&vault, &format!("{PLUGIN_FOLDER}/data.json"), r#"{"libraryBase": "Sources.base"}"#);
    let before = kept(&vault);
    shell.update_in(cx, |s, window, cx| s.set_vault(vault.clone(), window, cx));
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.notes.len()), 4);
    for (name, _) in shown {
        shell.update_in(cx, |s, window, cx| s.open(&vault.join(name), window, cx));
        cx.executor().advance_clock(SAVED);
        watch(cx);
        assert_eq!(kept(&vault), before, "after {name} was shown");
    }
    let (reopened, recent) = platform::config::load_config();
    assert_eq!(reopened, Some(vault.clone()));
    let (again, cx) = cx.add_window_view(|window, cx| Shell::new(reopened, recent, window, cx));
    settle(cx);
    let back = again.read_with(cx, |s, _| (s.pane().path.clone(), s.notes.len()));
    assert_eq!(back, (Some(vault.join("Last.md")), 4));
    assert_eq!(kept(&vault), before);
}

struct Unplugged;

impl Http for Unplugged {
    fn send(&self, _: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Err(HttpError::Offline("unplugged".into())) })
    }
}

#[gpui::test]
fn a_source_added_offline_keeps_what_was_typed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "add-offline");
    let server = crossref();
    ask(&shell, &server, cx);
    shell.update(cx, |s, _| {
        let index = s.indexing.index.clone().unwrap();
        s.library.shelf = Some(Arc::new(Shelf::with_network(index, Arc::new(Unplugged)).unwrap()));
    });
    let step = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.dialog_of::<Add>().unwrap().read(cx).step.clone());
    cx.simulate_keystrokes("secondary-shift-a");
    cx.simulate_input("10.5555/quiet");
    cx.simulate_keystrokes("enter");
    by_itself("no answer", cx, |cx| matches!(step(cx), Step::Failed(_)));
    assert!(matches!(step(cx), Step::Failed(why) if why.contains("is this computer online?")));
    assert_eq!(shell.read_with(cx, |s, cx| s.dialog_of::<Add>().unwrap().read(cx).text(cx)), "10.5555/quiet");
    assert!(!root.join("References").exists());
    ask(&shell, &server, cx);
    cx.simulate_keystrokes("enter");
    by_itself("the answer", cx, |cx| step(cx) == Step::Ready);
}
