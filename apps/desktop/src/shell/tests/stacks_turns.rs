//! Stacks Sync when one thing is asked while another is not over: starting, setting up, leaving, changing vault.

use futures::executor::block_on;

use super::{
    stacks_device::{Cx, Device, click, place, said, set_up, shown, until, up_to_date, vault},
    sync_turn::{Claim, Claimed, Turn, real},
    *,
};
use crate::actions::SetUpSync;

fn text(shell: &Entity<Shell>, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, _| s.stacks_said().map(|said| said.text).unwrap_or_default())
}

/// What ran has ended, and the folder is free.
fn free(root: &Path, cx: &mut Cx) -> Turn {
    let (root, mut turn) = (real(root), None);
    let mut taken = |_: &mut Cx| {
        turn = Turn::take(&root);
        turn.is_some()
    };
    assert!(until(cx, &mut taken));
    turn.unwrap()
}

// Each start that waited for its turn held a thread: here, where all share one, the test would never end.
#[gpui::test]
fn a_start_that_waits_for_the_one_before_holds_no_thread(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-clicks");
    let root = vault(&shell, &lab, cx);
    set_up(&shell, &root, &lab.join("bucket"), cx);
    shell.update(cx, |s, _| s.stop_stacks());
    let turn = free(&root, cx);
    shell.update_in(cx, |s, window, cx| s.open_stacks(window, cx));
    for _ in 0..6 {
        shell.update_in(cx, |s, window, cx| s.stacks_now(window, cx));
        settle(cx);
    }
    assert_eq!(text(&shell, cx), "Démarrage…");
    drop(turn);
    up_to_date(&shell, cx);
}

#[gpui::test]
fn a_folder_being_left_is_not_started_again(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-leaving");
    let root = vault(&shell, &lab, cx);
    set_up(&shell, &root, &lab.join("bucket"), cx);
    shell.update(cx, |s, _| s.stop_stacks());
    let turn = free(&root, cx);
    shell.update_in(cx, |s, window, cx| s.leave_stacks(window, cx));
    // What the button, the command and a round trip to another vault would do.
    shell.update_in(cx, |s, window, cx| s.stacks_now(window, cx));
    shell.update_in(cx, |s, window, cx| s.pause_stacks(window, cx));
    let other = lab.join("autre");
    fs::create_dir_all(&other).unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(other, window, cx));
    settle(cx);
    assert_eq!(text(&shell, cx), "", "the other vault is not concerned");
    shell.update_in(cx, |s, window, cx| s.set_vault(root.clone(), window, cx));
    settle(cx);
    assert_eq!(text(&shell, cx), "Arrêt…");
    assert!(!replica::settings::Settings::load(&root).unwrap().unwrap().on, "nor at the next launch");
    drop(turn);
    assert!(until(cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "n'est plus synchronisé"))));
    assert!(shell.read_with(cx, |s, _| s.stacks.settings.is_none() && s.stacks_said().is_none()));
    assert!(replica::settings::Settings::load(&root).unwrap().is_none());
}

#[gpui::test]
fn one_folder_is_set_up_once_at_a_time(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-twice");
    let (root, bucket) = (vault(&shell, &lab, cx), lab.join("bucket"));
    fs::create_dir_all(&bucket).unwrap();
    cx.dispatch_action(SetUpSync);
    settle(cx);
    let first = Claimed::new(&root, Claim::SettingUp).unwrap();
    cx.simulate_input(&format!("file:{}", bucket.display()));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shown(cx, "dialog-error") && shown(cx, "dialog-sync-setup"));
    cx.simulate_keystrokes("escape");
    cx.dispatch_action(SetUpSync);
    settle(cx);
    assert!(!shown(cx, "dialog-sync-setup"), "the form would be filled for nothing");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Configuration…")));
    assert!(replica::settings::Settings::load(&root).unwrap().is_none());
    drop(first);
    cx.dispatch_action(SetUpSync);
    settle(cx);
    assert!(shown(cx, "dialog-sync-setup"));
}

#[gpui::test]
fn a_vault_joined_and_not_opened_says_where_it_is(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-join-busy");
    let (open, bucket, here) = (vault(&shell, &lab, cx), lab.join("bucket"), lab.join("ici"));
    let mut other = Device::first(&lab.join("loin"), &bucket);
    other.pass();
    fs::create_dir_all(&here).unwrap();
    let invitation = other.invite();
    shell.update_in(cx, |s, window, cx| s.join_stacks(window, cx));
    settle(cx);
    cx.simulate_input(&invitation.to_text().unwrap());
    let form = shell.read_with(cx, |s, _| s.dialog_of::<crate::views::sync::guest::Guest>()).unwrap();
    form.update(cx, |form, cx| form.set_folder(here.clone(), cx));
    cx.simulate_keystrokes("enter");
    let mut guest = None;
    let mut saw = |_: &mut Cx| {
        guest = block_on(other.engine.asked(&invitation)).unwrap();
        guest.is_some()
    };
    assert!(until(cx, &mut saw), "{}", said(&shell, cx));
    assert!(until(cx, |cx| shown(cx, "sync-number")), "{}", said(&shell, cx));
    // Git is at work in the open vault: it cannot be left.
    shell.update(cx, |s, _| s.syncing = true);
    block_on(other.engine.admit(&invitation, &guest.unwrap())).unwrap();
    let told = |cx: &mut Cx| shell.read_with(cx, |s, _| s.told(Tone::Info, "Changer de coffre"));
    assert!(until(cx, told), "{}", said(&shell, cx));
    shell.read_with(cx, |s, _| {
        assert_eq!(s.vault.as_ref(), Some(&open));
        assert!(s.vaults.iter().any(|known| known.path == here), "« Switch vault » lists it");
        assert!(s.toasts.iter().any(|toast| toast.text.contains(&here.display().to_string())));
    });
}

#[gpui::test]
fn the_devices_of_one_vault_are_not_shown_in_another(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-other-devices");
    let root = vault(&shell, &lab, cx);
    set_up(&shell, &root, &lab.join("bucket"), cx);
    shell.update_in(cx, |s, window, cx| s.pause_stacks(window, cx));
    shell.update(cx, |s, cx| s.read_devices(cx));
    // It knows which vault it asks about.
    cx.run_until_parked();
    let other = lab.join("autre");
    fs::create_dir_all(&other).unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(other, window, cx));
    for _ in 0..60 {
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
        // The answer comes from another thread.
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(shell.read_with(cx, |s, _| s.stacks.devices.is_none()));
}

#[gpui::test]
fn two_devices_of_one_name_are_told_apart(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-twins");
    let (root, bucket) = (vault(&shell, &lab, cx), lab.join("bucket"));
    set_up(&shell, &root, &bucket, cx);
    for _ in 0..2 {
        let invite = shell.read_with(cx, |s, _| {
            s.stacks.live().unwrap().with(|engine| engine.invite(place(Path::new("/")), None).unwrap())
        });
        let invitation = block_on(invite).unwrap();
        let _joining = Device::ask(&invitation.to_text().unwrap(), "MacBook-Pro", &bucket);
        let admitted = shell.read_with(cx, |s, _| {
            s.stacks.live().unwrap().with(move |engine| {
                let guest = block_on(engine.asked(&invitation)).unwrap().unwrap();
                block_on(engine.admit(&invitation, &guest)).unwrap();
            })
        });
        block_on(admitted).unwrap();
    }
    shell.update(cx, |s, cx| s.read_devices(cx));
    let all = |cx: &mut Cx| shell.read_with(cx, |s, _| s.stacks.devices.clone().unwrap_or_default());
    assert!(until(cx, |cx| all(cx).len() == 3), "{}", said(&shell, cx));
    let mut titles = Vec::new();
    for (device, _) in all(cx).into_iter().filter(|(_, me)| !me) {
        let id = device.id.to_string();
        shell.update_in(cx, |s, window, cx| s.ask_take_off(device, window, cx));
        let title = shell.read_with(cx, |s, cx| {
            s.dialog_of::<crate::views::library::ask::Ask>().unwrap().read(cx).title().to_string()
        });
        assert!(title.contains(&id[..8]), "{title}");
        titles.push(title);
    }
    assert_ne!(titles[0], titles[1]);
    let me = all(cx).into_iter().find(|(_, me)| *me).unwrap().0;
    assert_eq!(sync_state::device_label(&me, &all(cx)), "Portable", "a name alone is enough when it is the only one");
}

#[gpui::test]
fn the_access_key_is_changed_while_the_vault_stays(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-access");
    let root = vault(&shell, &lab, cx);
    set_up(&shell, &root, &lab.join("bucket"), cx);
    let vault = shell.read_with(cx, |s, _| s.stacks.settings.as_ref().unwrap().vault);
    shell.update_in(cx, |s, window, cx| s.change_access(window, cx));
    settle(cx);
    cx.simulate_input("NOUVELLE");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shown(cx, "dialog-error"), "one key is missing");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("clé secrète");
    cx.simulate_keystrokes("enter");
    assert!(until(cx, |cx| !shown(cx, "dialog-sync-access-key")), "{}", said(&shell, cx));
    up_to_date(&shell, cx);
    let settings = shell.read_with(cx, |s, _| s.stacks.settings.clone()).unwrap();
    assert_eq!(settings.vault, vault);
    let invitation = replica::setup::aside(&settings).unwrap().invite(settings.place.clone(), None).unwrap();
    assert_eq!((invitation.access_key.as_str(), invitation.secret_key.as_str()), ("NOUVELLE", "clé secrète"));
}

/// Another key is being tried: the window takes no rule it would lose, and no « stop » it would not do.
#[gpui::test]
fn nothing_is_taken_while_the_access_key_changes(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-rekeying");
    let root = vault(&shell, &lab, cx);
    set_up(&shell, &root, &lab.join("bucket"), cx);
    let claimed = Claimed::new(&root, Claim::Rekeying).unwrap();
    let lines = vec!["Prive/".to_string()];
    let refused = shell.update_in(cx, |s, window, cx| s.set_stacks_rules(lines.clone(), window, cx));
    assert_eq!(refused, Err("Changement de la clé d'accès…".into()));
    shell.update_in(cx, |s, window, cx| s.ask_leave_stacks(window, cx));
    settle(cx);
    assert!(!shown(cx, "dialog-confirm") && shell.read_with(cx, |s, _| s.told(Tone::Info, "clé d'accès")));
    drop(claimed);
    // The question was open already.
    shell.update_in(cx, |s, window, cx| s.ask_leave_stacks(window, cx));
    let claimed = Claimed::new(&root, Claim::Rekeying).unwrap();
    shell.update(cx, |s, _| s.toasts.clear());
    click(cx, "dialog-confirm");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "clé d'accès")));
    assert!(replica::settings::Settings::load(&root).unwrap().unwrap().on);
    drop(claimed);
    shell.update_in(cx, |s, window, cx| s.set_stacks_rules(lines, window, cx)).unwrap();
}

/// After the yes, the device is in: closing the window is no refusal.
#[gpui::test]
fn escape_while_a_device_is_let_in_says_nothing_else(cx: &mut TestAppContext) {
    use crate::views::{library::dialog::Step, sync::host::Host};
    let (lab, shell, cx, _config) = start(cx, "stacks-admitting");
    let root = vault(&shell, &lab, cx);
    set_up(&shell, &root, &lab.join("bucket"), cx);
    for running in [false, true] {
        shell.update_in(cx, |s, window, cx| s.add_device(window, cx));
        let host = shell.read_with(cx, |s, _| s.dialog_of::<Host>()).unwrap();
        assert!(until(cx, |cx| shown(cx, "sync-copy")), "{}", said(&shell, cx));
        host.update(cx, |host, cx| {
            host.ask("Portable".into(), "1234".into(), cx);
            if running {
                host.step = Step::Running("…".into());
            }
        });
        settle(cx);
        shell.update(cx, |s, _| s.toasts.clear());
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(shell.read_with(cx, |s, _| s.dialog_of::<Host>().is_none()));
        assert_eq!(shell.read_with(cx, |s, _| s.told(Tone::Info, "pas été accepté")), !running);
    }
}
