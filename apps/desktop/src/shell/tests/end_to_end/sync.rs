//! Stacks Sync, by hand: a vault set up in the window over a bucket in a folder, another device let in, and notes that
//! go both ways.

use super::{
    stacks_device::{Cx, Device, click, said, shown, until, up_to_date},
    *,
};
use crate::actions::{AddDevice, PauseSync, SetUpSync, SyncNow};

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let shell = &j.shell;
    let lab = j.root.join("stacks-sync");
    let (bucket, here, there) = (lab.join("bucket"), lab.join("ici"), lab.join("ailleurs"));
    fs::create_dir_all(&bucket).unwrap();
    fs::create_dir_all(&here).unwrap();
    fs::write(here.join("Carnet.md"), "# Carnet\n\nun\ndeux\ntrois\n").unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(here.clone(), window, cx));
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.open_note(&here.join("Carnet.md"), cx));
    settle(cx);
    assert!(!shown(cx, "status-sync"), "nothing is said of a vault that is not synced");

    // The form: what is missing is said in it, and what was typed stays.
    cx.dispatch_action(SetUpSync);
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shown(cx, "dialog-sync-setup"));
    assert!(shell.read_with(cx, |s, _| s.stacks.settings.is_none() && s.toasts.iter().all(|t| t.tone != Tone::Failed)));
    cx.simulate_input(&format!("file:{}", lab.join("absent").display()));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shown(cx, "dialog-sync-setup"), "no such folder");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input(&format!("file:{}", bucket.display()));
    cx.simulate_keystrokes("enter");
    assert!(until(cx, |cx| !shown(cx, "dialog-sync-setup")), "{}", said(shell, cx));
    up_to_date(shell, cx);
    assert!(shown(cx, "status-sync") && shown(cx, "nav-sync"));

    // Another device uses the code. Enter does not let it in: only the button does.
    cx.dispatch_action(AddDevice);
    assert!(until(cx, |cx| shown(cx, "sync-copy")), "{}", said(shell, cx));
    assert!(shown(cx, "sync-qr"));
    click(cx, "sync-copy");
    let code = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    let joining = Device::ask(&code, "Téléphone\u{202e}\n", &bucket);
    assert!(until(cx, |cx| shown(cx, "sync-guest-name")), "{}", said(shell, cx));
    assert!(!shown(cx, "sync-code-text"), "a code that was used is not shown");
    assert_ne!(cx.read_from_clipboard().and_then(|item| item.text()), Some(code), "nor left on the clipboard");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shown(cx, "sync-admit"));
    click(cx, "sync-admit");
    assert!(until(cx, |cx| !shown(cx, "sync-guest-name")), "{}", said(shell, cx));
    let mut other = Device::joined(&joining, &there, &bucket);
    other.pass();
    assert_eq!(other.text("Carnet.md"), "# Carnet\n\nun\ndeux\ntrois\n");
    let names = |s: &Shell| -> Vec<String> {
        s.stacks.devices.iter().flatten().map(|(member, _)| sync_state::device_name(&member.name)).collect()
    };
    assert!(until(cx, |cx| shell.read_with(cx, |s, _| names(s).len() == 2)));
    assert!(shell.read_with(cx, |s, _| names(s).contains(&"Téléphone".to_string())));

    // What is typed here arrives there, by itself.
    cx.simulate_keystrokes("secondary-home down down");
    cx.simulate_input("zéro");
    cx.simulate_keystrokes("enter");
    let arrived = until(cx, |_| {
        other.pass();
        other.text("Carnet.md") == "# Carnet\n\nzéro\nun\ndeux\ntrois\n"
    });
    assert!(arrived, "{:?} {}", other.text("Carnet.md"), said(shell, cx));

    // What is written there joins the open note, and what is being typed in it stays.
    other.write("Carnet.md", "# Carnet\n\nzéro\nun\ndeux\ntrois\nquatre\n");
    other.write("Venue d'ailleurs.md", "# Venue d'ailleurs\n");
    other.pass();
    cx.simulate_input("en cours ");
    cx.dispatch_action(SyncNow);
    let both = "# Carnet\n\nzéro\nen cours un\ndeux\ntrois\nquatre\n";
    assert!(until(cx, |cx| j.text(cx) == both), "{:?} {}", j.text(cx), said(shell, cx));
    assert!(until(cx, |cx| shell.read_with(cx, |s, _| s.notes.iter().any(|n| n.name == "Venue d'ailleurs"))));
    assert!(until(cx, |_| {
        other.pass();
        other.text("Carnet.md") == both
    }));

    // Paused, both change one line: both versions are kept, and that is said.
    cx.dispatch_action(PauseSync);
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.stacks_said().unwrap().text == "En pause"));
    other.write("Venue d'ailleurs.md", "# Venue de là-bas\n");
    other.pass();
    fs::write(here.join("Venue d'ailleurs.md"), "# Venue d'ici\n").unwrap();
    cx.dispatch_action(PauseSync);
    let told = |cx: &mut Cx| shell.read_with(cx, |s, _| s.told(Tone::Info, "Modifié sur deux appareils"));
    assert!(until(cx, told), "{}", said(shell, cx));
    let conflicts = shell.read_with(cx, |s, _| s.stacks.status.as_ref().unwrap().conflicts.clone());
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(here.join(conflicts[0].as_str()).exists());

    // Leaving the vault for another ends its sync.
    shell.update_in(cx, |s, window, cx| s.set_vault(j.root.to_path_buf(), window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.stacks_said().is_none()));
}
