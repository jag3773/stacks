//! What the app does with the library by itself.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;
use crate::views::library::inbox::InboxList;
use ::library::traits::{Http, HttpError, Request, Response};
use futures::future::BoxFuture;
use host::VaultIndex;

const NOTE: &str = "References/quistQuietHarbours2020.md";
const CLIP: &str = "---\nurl: https://quiet.example/page\ndoi: 10.5555/quiet\n---\nLu en mer.\n";

const ON: &str = r#"{"app": {"automations": true}}"#;
const OFF: &str = r#"{"app": {"automations": false}}"#;

/// A clip dropped in the inbox is filed once, asked about once, and told once.
#[gpui::test]
fn a_dropped_clip_is_filed_by_itself(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "auto-clip");
    let server = crossref();
    ask(&shell, &server, cx);
    write(&root, "Inbox/clip.md", CLIP);
    by_itself("filed", cx, |_| root.join(NOTE).exists());
    let text = fs::read_to_string(root.join(NOTE)).unwrap();
    assert!(text.contains("citekey: quistQuietHarbours2020") && text.contains("Lu en mer."), "{text}");
    by_itself("told", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "quistQuietHarbours2020")));
    for _ in 0..20 {
        pass(1000, cx);
    }
    assert!(!root.join("Inbox/clip.md").exists());
    assert_eq!(fs::read_dir(root.join("References")).unwrap().count(), 1);
    assert_eq!(server.asked().iter().filter(|path| path.contains("crossref")).count(), 1);
    // Turned off, the next one stays.
    settings(&root, OFF, cx);
    write(&root, "Inbox/autre.md", CLIP);
    for _ in 0..10 {
        pass(1000, cx);
    }
    assert!(root.join("Inbox/autre.md").exists());
    // Turned on again, it is looked at: the library has that page, so it stays, and that is told with a way there.
    settings(&root, ON, cx);
    by_itself("told that it is there", cx, |cx| cx.debug_bounds("toast-offer").is_some());
    click("toast-offer", cx);
    let list = shell.read_with(cx, |s, _| s.dialog_of::<InboxList>()).expect("the inbox");
    let items = list.read_with(cx, |list, _| list.items().to_vec());
    assert!(items[0].0.name() == "autre.md" && items[0].1.is_some(), "{items:?}");
    assert_eq!(fs::read_dir(root.join("References")).unwrap().count(), 1);
}

/// A network that may be unplugged.
struct Cable {
    network: Arc<dyn Http>,
    up: Arc<AtomicBool>,
    refused: Arc<AtomicUsize>,
}

impl Http for Cable {
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        if self.up.load(Ordering::SeqCst) {
            return self.network.send(request);
        }
        self.refused.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(HttpError::Offline("débranché".into())) })
    }
}

/// What waited while the app was closed is filed. Without the network the page says why, and the item is tried again.
#[gpui::test]
fn without_the_network_it_waits_and_says_so(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "auto-offline");
    let other = root.join("Coffre");
    write(&other, "Inbox/clip.md", CLIP);
    shell.update_in(cx, |s, window, cx| s.set_vault(other.clone(), window, cx));
    settle(cx);
    let (server, up) = (crossref(), Arc::new(AtomicBool::new(false)));
    let refused = Arc::new(AtomicUsize::new(0));
    ask(&shell, &server, cx);
    let network = Arc::new(Cable { network: server.network(), up: up.clone(), refused: refused.clone() });
    shell.update(cx, |s, _| {
        let index = s.indexing.index.clone().unwrap();
        s.library.shelf = Some(Arc::new(Shelf::with_network(index, network).unwrap()));
    });
    by_itself("tried", cx, |cx| shell.read_with(cx, |s, _| !s.library.stayed.is_empty()));
    assert!(other.join("Inbox/clip.md").exists());
    by_itself("said", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Info, "Réseau injoignable")));
    // Tried again, in silence: it was said once.
    let before = refused.load(Ordering::SeqCst);
    shell.update(cx, |s, _| s.toasts.clear());
    by_itself("tried again", cx, |_| refused.load(Ordering::SeqCst) > before);
    // What there is to say is said a little later, and leaves by itself.
    for _ in 0..20 {
        cx.executor().advance_clock(Duration::from_millis(500));
        settle(cx);
        assert!(!shell.read_with(cx, |s, _| s.told(Tone::Info, "Réseau injoignable")));
    }
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    let list = shell.read_with(cx, |s, _| s.dialog_of::<InboxList>()).unwrap();
    assert!(list.read_with(cx, |list, _| list.items()[0].1.is_some()) && cx.debug_bounds("inbox-why-0").is_some());
    // « File it now », and it still does not go: the page says so again.
    cx.simulate_keystrokes("enter");
    until("tried by hand", cx, |cx| {
        list.read_with(cx, |list, _| list.step == crate::views::library::dialog::Step::Ready)
    });
    assert!(other.join("Inbox/clip.md").exists());
    cx.simulate_keystrokes("escape");
    up.store(true, Ordering::SeqCst);
    for _ in 0..4 {
        pass(60_000, cx);
    }
    by_itself("filed", cx, |_| other.join(NOTE).exists());
    by_itself("forgotten", cx, |cx| shell.read_with(cx, |s, _| s.library.stayed.is_empty()));
}

/// Two copies of the app on one vault: the second does nothing by itself until the first is gone.
#[gpui::test]
fn one_copy_of_the_app_works_by_itself(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "auto-two");
    // Another copy has the place first.
    settings(&root, OFF, cx);
    let server = crossref();
    ask(&shell, &server, cx);
    pass(1000, cx);
    let other = VaultIndex::open(&root).unwrap();
    let place = other.automating().expect("off, this one left it");
    settings(&root, ON, cx);
    write(&root, "Inbox/clip.md", CLIP);
    for _ in 0..10 {
        pass(5000, cx);
    }
    assert!(root.join("Inbox/clip.md").exists() && server.asked().is_empty());
    drop(place);
    pass(30_000, cx);
    by_itself("filed", cx, |_| root.join(NOTE).exists());
    assert!(other.automating().is_none());
}

/// An identifier added to the properties completes the source, once its cell is left and the note is saved.
#[gpui::test]
fn a_property_that_is_being_typed_waits(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "auto-complete");
    write(&root, "References/brouillon.md", "---\ntitle: Ports\n---\nMoi.\n");
    watch(cx);
    let server = crossref();
    ask(&shell, &server, cx);
    pass(1000, cx);
    let note = root.join("References/brouillon.md");
    shell.update_in(cx, |s, window, cx| s.open(&note, window, cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-;");
    settle(cx);
    cx.simulate_input("doi");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("10.5555/quiet");
    cx.simulate_keystrokes("enter");
    // Another one at once: whoever types there is not done.
    cx.simulate_keystrokes("secondary-;");
    settle(cx);
    cx.simulate_input("lieu");
    for _ in 0..10 {
        pass(1000, cx);
    }
    assert!(fs::read_to_string(&note).unwrap().contains("doi: 10.5555/quiet"), "it is saved");
    assert!(server.asked().is_empty(), "{:?}", server.asked());
    cx.simulate_keystrokes("escape escape");
    by_itself("completed", cx, |_| root.join(NOTE).exists());
    until("the pane follows", cx, |cx| {
        shell.read_with(cx, |s, cx| {
            s.pane().path == Some(root.join(NOTE)) && s.pane().editor.read(cx).text().contains("Ada Quist")
        })
    });
    let text = fs::read_to_string(root.join(NOTE)).unwrap();
    assert!(text.contains("[[Ada Quist]]") && text.ends_with("Moi.\n"), "{text}");
}
