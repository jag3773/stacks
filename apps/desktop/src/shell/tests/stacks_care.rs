//! Stacks Sync sends nothing, and deletes nothing, that the user did not mean: a rule half typed, the defaults put back,
//! a yes given before other files went missing, rules changed while it waits.

use futures::executor::block_on;

use super::{
    stacks_device::{Cx, click, place, said, set_up, shown, until, up_to_date, vault},
    *,
};

fn kept(root: &Path) -> Vec<String> {
    replica::settings::Settings::load(root).unwrap().unwrap().rules
}

/// A vault whose folder `Prive` stays on this device.
fn private(shell: &Entity<Shell>, lab: &Path, cx: &mut Cx) -> PathBuf {
    let (root, bucket) = (vault(shell, lab, cx), lab.join("bucket"));
    fs::create_dir_all(root.join("Prive")).unwrap();
    fs::write(root.join("Prive/secret.md"), "secret\n").unwrap();
    fs::create_dir_all(&bucket).unwrap();
    let mut wish = sync_setup::wish(&root, "Portable".into(), false);
    wish.rules.push("Prive/".into());
    replica::setup::create(&wish, place(&bucket), "", "").unwrap();
    cx.simulate_resize(gpui::size(px(1200.), px(2400.)));
    root
}

fn sent(shell: &Entity<Shell>, cx: &mut Cx) -> bool {
    let there = shell.read_with(cx, |s, _| {
        s.stacks.live().unwrap().with(|engine| {
            engine.saved().rows.iter().any(|(path, row)| path.as_str() == "Prive/secret.md" && row.there().is_some())
        })
    });
    block_on(there).unwrap()
}

/// Opens the editor, and takes three letters off the last rule.
fn half_type(shell: &Entity<Shell>, root: &Path, cx: &mut Cx) -> usize {
    shell.update_in(cx, |s, window, cx| s.edit_stacks_rules(window, cx));
    settle(cx);
    let at = kept(root).len() - 1;
    let line = cx.debug_bounds(leak(format!("sync-rule-{at}"))).unwrap();
    cx.simulate_click(gpui::point(line.origin.x + px(40.), line.center().y), gpui::Modifiers::default());
    cx.simulate_keystrokes("end backspace backspace backspace");
    settle(cx);
    at
}

#[gpui::test]
fn a_rule_half_typed_lets_nothing_through(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-half");
    let root = private(&shell, &lab, cx);
    shell.update_in(cx, |s, window, cx| s.open_stacks(window, cx));
    up_to_date(&shell, cx);
    let before = kept(&root);

    let at = half_type(&shell, &root, cx);
    assert!(shown(cx, "sync-rules-waits"), "it is said that the rule is not applied");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    cx.deactivate_window();
    cx.update(|window, _| window.refresh());
    settle(cx);
    assert_eq!(kept(&root), before, "another window was looked at");
    // Nor by a box, nor by the cross of a rule.
    click(cx, "sync-kind-pdf");
    click(cx, leak(format!("sync-rule-remove-{}", at + 1)));
    assert_eq!(kept(&root), before);
    assert!(shown(cx, "sync-rules-waits"));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!shown(cx, "dialog-sync-rules"));
    assert_eq!(kept(&root), before);

    let _ = half_type(&shell, &root, cx);
    cx.simulate_keystrokes("tab");
    settle(cx);
    assert_eq!(kept(&root), before);
    up_to_date(&shell, cx);
    assert!(!sent(&shell, cx));
    // Enter is a yes.
    let line = cx.debug_bounds(leak(format!("sync-rule-{at}"))).unwrap();
    cx.simulate_click(gpui::point(line.origin.x + px(40.), line.center().y), gpui::Modifiers::default());
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(kept(&root)[at], "Pri");
    assert!(!shown(cx, "dialog-sync-rules"));
}

#[gpui::test]
fn the_defaults_replace_the_rules_only_once_confirmed(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-defaults");
    let root = private(&shell, &lab, cx);
    shell.update_in(cx, |s, window, cx| s.open_stacks(window, cx));
    up_to_date(&shell, cx);
    let before = kept(&root);
    shell.update_in(cx, |s, window, cx| s.edit_stacks_rules(window, cx));
    click(cx, "sync-rules-defaults");
    click(cx, "sync-kind-pdf");
    assert!(shown(cx, "sync-rules-waits"));
    assert_eq!(kept(&root), before);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(kept(&root), before);
    shell.update_in(cx, |s, window, cx| s.edit_stacks_rules(window, cx));
    click(cx, "sync-rules-defaults");
    click(cx, "dialog-confirm");
    assert_eq!(kept(&root), logic::sync::filter::Rules::defaults());
}

#[gpui::test]
fn rules_changed_while_another_program_syncs_are_those_that_count(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-late-rules");
    let root = private(&shell, &lab, cx);
    let mut settings = replica::settings::Settings::load(&root).unwrap().unwrap();
    assert_eq!(settings.rules.pop().as_deref(), Some("Prive/"));
    settings.save().unwrap();
    let held = replica::setup::open(&settings).unwrap();
    shell.update_in(cx, |s, window, cx| s.open_stacks(window, cx));
    let waits = |cx: &mut Cx| said(&shell, cx).contains("un autre programme");
    assert!(until(cx, waits), "{}", said(&shell, cx));
    settings.rules.push("Prive/".into());
    let lines = settings.rules.clone();
    shell.update_in(cx, |s, window, cx| s.set_stacks_rules(lines, window, cx)).unwrap();
    drop(held);
    up_to_date(&shell, cx);
    assert!(!sent(&shell, cx));
}

#[gpui::test]
fn a_yes_is_for_the_files_that_were_missing_then(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-yes");
    let (root, bucket, away) = (vault(&shell, &lab, cx), lab.join("bucket"), lab.join("parti"));
    for n in 0..90 {
        fs::write(root.join(format!("N{n}.md")), format!("# {n}\n")).unwrap();
    }
    set_up(&shell, &root, &bucket, cx);
    let lose = |from: usize, to: usize| {
        (from..to).for_each(|n| fs::remove_file(root.join(format!("N{n}.md"))).unwrap());
    };
    lose(0, 50);
    assert!(until(cx, |cx| shown(cx, "dialog-confirm")), "{}", said(&shell, cx));
    // The bucket goes away, then comes the yes, then other files disappear.
    fs::rename(&bucket, &away).unwrap();
    click(cx, "dialog-confirm");
    let started = std::time::Instant::now();
    assert!(until(cx, |cx| !said(&shell, cx).contains("50 fichiers")), "{}", said(&shell, cx));
    assert!(started.elapsed() < std::time::Duration::from_secs(10), "the yes is seen at once");
    // The bucket is tried for half a minute before it is said to be away: about as long as one `until`.
    let waits = |cx: &mut Cx| said(&shell, cx).contains("En attente");
    assert!(until(cx, waits) || until(cx, waits), "{}", said(&shell, cx));
    lose(50, 89);
    fs::rename(&away, &bucket).unwrap();
    assert!(until(cx, |cx| shown(cx, "dialog-confirm")), "{}", said(&shell, cx));
    let there = shell.read_with(cx, |s, _| {
        let live = s.stacks.live().unwrap();
        live.with(|engine| engine.saved().rows.values().filter(|row| row.there().is_some()).count())
    });
    assert_eq!(block_on(there), Ok(90), "nothing was deleted elsewhere");
}

#[gpui::test]
fn a_disk_in_the_place_of_the_bucket_is_waited_for(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-disk");
    let (root, bucket, away) = (vault(&shell, &lab, cx), lab.join("bucket"), lab.join("parti"));
    fs::create_dir_all(&bucket).unwrap();
    let wish = sync_setup::wish(&root, "Portable".into(), false);
    replica::setup::create(&wish, place(&bucket), "", "").unwrap();
    fs::rename(&bucket, &away).unwrap();
    shell.update_in(cx, |s, window, cx| s.open_stacks(window, cx));
    let mood = |cx: &mut Cx| shell.read_with(cx, |s, _| s.stacks_said().unwrap().mood);
    assert!(until(cx, |cx| mood(cx) == sync_state::Mood::Waits), "{}", said(&shell, cx));
    assert!(shell.read_with(cx, |s, _| s.toasts.is_empty()), "no alarm for a disk to plug in");
    fs::rename(&away, &bucket).unwrap();
    up_to_date(&shell, cx);
}

#[gpui::test]
fn a_bucket_that_is_gone_is_told_once_and_the_keys_can_be_changed(cx: &mut TestAppContext) {
    let (lab, shell, cx, _config) = start(cx, "stacks-gone");
    let root = vault(&shell, &lab, cx);
    set_up(&shell, &root, &lab.join("bucket"), cx);
    cx.simulate_resize(gpui::size(px(1200.), px(2400.)));
    shell.update_in(cx, |s, window, cx| s.show_stacks(window, cx));
    settle(cx);
    assert!(shown(cx, "settings-stacks-devices-add") && !shown(cx, "settings-stacks-devices-access"));
    let gone = ::sync::SyncError::Bucket(::sync::BucketError::NoBucket);
    shell.update(cx, |s, cx| {
        s.stop_stacks();
        s.stacks.settings.as_mut().unwrap().place.endpoint = "https://s3.exemple.invalid".into();
        s.stacks.held = Some(gone.clone());
        s.say_waits(&gone, cx);
        s.say_waits(&gone, cx);
        assert_eq!(s.toasts.iter().filter(|toast| toast.tone == Tone::Failed).count(), 1);
        let said = s.stacks_said().unwrap();
        assert_eq!((said.mood, said.text.starts_with("En attente")), (sync_state::Mood::Stopped, true));
        cx.notify();
    });
    settle(cx);
    assert!(shown(cx, "nav-sync-broken"));
    click(cx, "settings-stacks-devices-access");
    assert!(shown(cx, "dialog-sync-access-key"));
}
