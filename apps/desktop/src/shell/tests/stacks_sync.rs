//! Stacks Sync in the window: the form, the rules, missing files, joining, another program, and leaving.

use futures::executor::block_on;

use super::{
    stacks_device::{Cx, Device, click, said, set_up, shown, until, up_to_date, vault},
    *,
};
use crate::actions::{JoinVault, SetUpSync, SyncNow, SyncSettings};

fn rules(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<String> {
    let root = shell.read_with(cx, |s, _| s.stacks.settings.as_ref().unwrap().root.clone());
    replica::settings::Settings::load(&root).unwrap().unwrap().rules
}

#[gpui::test]
fn the_form_says_what_is_missing_and_forgets_the_keys(cx: &mut TestAppContext) {
    let (_lab, shell, cx, _config) = start(cx, "stacks-form");
    cx.dispatch_action(SetUpSync);
    settle(cx);
    cx.simulate_input("https://s3.exemple.invalid");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("coffre");
    click(cx, "sync-secret");
    cx.simulate_input("clé très secrète");
    cx.simulate_keystrokes("secondary-a secondary-c");
    assert_ne!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("clé très secrète"));
    cx.simulate_keystrokes("enter");
    settle(cx);
    // One key is missing: the form stays, no message says it elsewhere, and nothing was set up.
    assert!(shown(cx, "dialog-sync-setup"));
    assert!(shell.read_with(cx, |s, _| s.toasts.is_empty() && s.stacks.settings.is_none()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!shown(cx, "dialog-sync-setup"));
}

#[gpui::test]
fn rules_are_applied_once_done_and_a_wrong_one_is_refused(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-rules");
    let (root, bucket) = (vault(&shell, &lab, cx), lab.join("bucket"));
    set_up(&shell, &root, &bucket, cx);
    let defaults = rules(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.edit_stacks_rules(window, cx));
    settle(cx);
    click(cx, "sync-kind-pdf");
    assert_eq!(rules(&shell, cx), defaults, "not before « Done »");
    click(cx, "dialog-confirm");
    assert_eq!(rules(&shell, cx)[0], "type:pdf");
    shell.update_in(cx, |s, window, cx| s.edit_stacks_rules(window, cx));
    settle(cx);
    click(cx, "sync-kind-pdf");
    // A wrong line is refused, and stays as it was typed.
    click(cx, "sync-rules-add");
    cx.simulate_input("larger:beaucoup");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(rules(&shell, cx)[0], "type:pdf", "nothing is applied if one is wrong");
    assert!(shown(cx, leak(format!("sync-rule-{}", defaults.len()))));
    click(cx, leak(format!("sync-rule-remove-{}", defaults.len())));
    // Nothing is left out by force: git's folder too is only a rule.
    fs::create_dir(root.join(".git")).unwrap();
    let git = defaults.iter().position(|rule| rule.contains(".git")).unwrap();
    click(cx, leak(format!("sync-rule-remove-{git}")));
    assert!(shown(cx, "sync-rules-warning"), "said before it is done");
    click(cx, "dialog-confirm");
    assert!(!rules(&shell, cx).iter().any(|rule| rule == &defaults[git]));
    shell.update_in(cx, |s, window, cx| s.edit_stacks_rules(window, cx));
    settle(cx);
    assert!(shown(cx, "sync-rules-warning"));
    click(cx, "sync-rules-defaults");
    click(cx, "dialog-confirm");
    assert_eq!(rules(&shell, cx), defaults);
}

#[gpui::test]
fn many_missing_files_are_deleted_elsewhere_only_after_a_yes(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-missing");
    let (root, bucket) = (vault(&shell, &lab, cx), lab.join("bucket"));
    for n in 0..30 {
        fs::write(root.join(format!("Note {n}.md")), format!("# Note {n}\n")).unwrap();
    }
    set_up(&shell, &root, &bucket, cx);
    for n in 0..30 {
        fs::remove_file(root.join(format!("Note {n}.md"))).unwrap();
    }
    assert!(until(cx, |cx| shown(cx, "dialog-confirm")), "{}", said(&shell, cx));
    let stopped = |cx: &mut Cx| shell.read_with(cx, |s, _| s.stacks_said().unwrap().mood == sync_state::Mood::Stopped);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shown(cx, "dialog-confirm") && stopped(cx), "Enter is not a yes");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!shown(cx, "dialog-confirm") && stopped(cx));
    // « Sync now » asks again.
    cx.dispatch_action(SyncNow);
    assert!(until(cx, |cx| shown(cx, "dialog-confirm")), "{}", said(&shell, cx));
    click(cx, "dialog-confirm");
    up_to_date(&shell, cx);
}

#[gpui::test]
fn a_vault_is_joined_with_the_code_of_another_device(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-join");
    let (bucket, far, here) = (lab.join("bucket"), lab.join("loin"), lab.join("ici"));
    let mut other = Device::first(&far, &bucket);
    other.write("Carnet.md", "# Carnet\n");
    other.pass();
    fs::create_dir_all(&here).unwrap();
    let invitation = other.invite();

    cx.dispatch_action(JoinVault);
    settle(cx);
    cx.simulate_input(&invitation.to_text().unwrap());
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(!shown(cx, "sync-number"), "a folder is missing");
    let form = shell.read_with(cx, |s, _| s.dialog_of::<crate::views::sync::guest::Guest>()).unwrap();
    form.update(cx, |form, cx| form.set_folder(here.clone(), cx));
    cx.simulate_keystrokes("enter");
    let mut guest = None;
    let mut saw = |_: &mut Cx| {
        guest = block_on(other.engine.asked(&invitation)).unwrap();
        guest.is_some()
    };
    assert!(until(cx, &mut saw), "{}", said(&shell, cx));
    let guest = guest.unwrap();
    assert!(until(cx, |cx| shown(cx, "sync-number")), "{}", said(&shell, cx));
    assert_eq!(form.read_with(cx, |form, _| form.number.clone()).unwrap(), guest.number);
    block_on(other.engine.admit(&invitation, &guest)).unwrap();
    // The window goes to the vault, and its notes come.
    assert!(until(cx, |cx| shell.read_with(cx, |s, _| s.vault.as_deref() == Some(&*here))), "{}", said(&shell, cx));
    up_to_date(&shell, cx);
    assert_eq!(fs::read_to_string(here.join("Carnet.md")).unwrap(), "# Carnet\n");
    assert!(until(cx, |cx| shell.read_with(cx, |s, _| s.notes.iter().any(|n| n.name == "Carnet"))));
}

#[gpui::test]
fn the_settings_show_the_state_and_take_a_device_off(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-settings");
    let root = vault(&shell, &lab, cx);
    let (bucket, far) = (lab.join("bucket"), lab.join("loin"));
    cx.simulate_resize(gpui::size(px(1200.), px(2400.)));
    cx.dispatch_action(SyncSettings);
    settle(cx);
    assert!(shown(cx, "settings-stacks-setup") && shown(cx, "settings-stacks-join"));
    assert!(!shown(cx, "settings-stacks-rules-edit"), "only the first row, until it is set up");
    set_up(&shell, &root, &bucket, cx);
    settle(cx);
    for id in ["settings-stacks-state", "settings-stacks-now", "settings-stacks-pause", "settings-stacks-rules-edit"] {
        assert!(shown(cx, id), "{id}");
    }
    let invite = shell.read_with(cx, |s, _| {
        s.stacks.live().unwrap().with(|e| e.invite(stacks_device::place(Path::new("/")), None).unwrap())
    });
    let invitation = block_on(invite).unwrap();
    let joining = Device::ask(&invitation.to_text().unwrap(), "Perdu", &bucket);
    let admitted = shell.read_with(cx, |s, _| {
        s.stacks.live().unwrap().with(move |engine| {
            let guest = block_on(engine.asked(&invitation)).unwrap().unwrap();
            block_on(engine.admit(&invitation, &guest)).unwrap();
        })
    });
    block_on(admitted).unwrap();
    let mut other = Device::joined(&joining, &far, &bucket);
    other.pass();
    shell.update(cx, |s, cx| s.read_devices(cx));
    let off = |cx: &mut Cx| {
        ["settings-stacks-devices-off-0", "settings-stacks-devices-off-1"].into_iter().find(|id| shown(cx, id))
    };
    assert!(until(cx, |cx| off(cx).is_some()), "{}", said(&shell, cx));
    let off = off(cx).unwrap();
    click(cx, off);
    assert!(shown(cx, "dialog-confirm"));
    click(cx, "dialog-confirm");
    assert!(until(cx, |cx| !shown(cx, off) && !shown(cx, "dialog-confirm")), "{}", said(&shell, cx));
    let gone = block_on(other.engine.catch_up());
    assert!(matches!(gone, Err(::sync::SyncError::Revoked)), "{gone:?}");
}

#[gpui::test]
fn another_program_that_syncs_the_folder_is_waited_for(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-in-use");
    let (root, bucket) = (vault(&shell, &lab, cx), lab.join("bucket"));
    fs::create_dir_all(&bucket).unwrap();
    let wish = sync_setup::wish(&root, "Portable".into(), false);
    let settings = replica::setup::create(&wish, stacks_device::place(&bucket), "", "").unwrap();
    let held = replica::setup::open(&settings).unwrap();
    shell.update_in(cx, |s, window, cx| s.open_stacks(window, cx));
    let waits = |cx: &mut Cx| shell.read_with(cx, |s, _| s.stacks_said().unwrap());
    assert!(until(cx, |cx| waits(cx).mood == sync_state::Mood::Waits), "{}", said(&shell, cx));
    assert!(waits(cx).text.contains("un autre programme"), "{:?}", waits(cx));
    assert!(shell.read_with(cx, |s, _| s.toasts.is_empty()), "it is said where sync is shown, and nowhere else");
    drop(held);
    up_to_date(&shell, cx);

    // Stopping asks, then the files stay and the settings go.
    shell.update_in(cx, |s, window, cx| s.ask_leave_stacks(window, cx));
    click(cx, "dialog-confirm");
    assert!(until(cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "n'est plus synchronisé"))));
    assert!(shell.read_with(cx, |s, _| s.stacks_said().is_none()));
    assert!(replica::settings::Settings::load(&root).unwrap().is_none());
}

#[gpui::test]
fn the_welcome_screen_joins_a_vault_too(cx: &mut TestAppContext) {
    let lab = TempDir::new("stacks-welcome");
    let _config = isolated_config(&lab);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(None, Vec::new(), window, cx));
    settle(cx);
    click(cx, "welcome-join");
    assert!(shown(cx, "sync-code"), "the form is drawn without a vault");
    cx.simulate_input("ceci n'est pas un code");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shown(cx, "sync-code") && !shown(cx, "sync-number"));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!shown(cx, "sync-code") && shell.read_with(cx, |s, _| s.vault.is_none()));
}
