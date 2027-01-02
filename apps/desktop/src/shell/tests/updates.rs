use super::*;
use update::{Ready, Release};

fn release(version: &str) -> Release {
    Release { version: version.into(), asset: Some("https://x/y".into()) }
}

fn staged(root: &Path) -> Ready {
    for (dir, text) in [("new", "new one"), ("Stacks.app", "old one")] {
        fs::create_dir_all(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("stacks"), text).unwrap();
    }
    Ready::of("9.9.9", &root.join("new"), &root.join("Stacks.app"))
}

#[gpui::test]
fn a_new_version_is_installed_told_or_ignored(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "updates-choice");
    let place = TempDir::new("updates-choice-app");
    for (choice, kept, told) in
        [(Updates::Install, true, true), (Updates::Tell, false, true), (Updates::Off, false, false)]
    {
        shell.update_in(cx, |s, window, cx| {
            s.set_updates(choice, window, cx);
            s.downloaded(release("9.9.9"), Ok(staged(&place)), window, cx);
        });
        assert_eq!(shell.read_with(cx, |s, _| (s.update_job.ready.is_some(), s.update.is_some())), (kept, told));
        if cfg!(target_os = "macos") {
            assert_eq!(place.join("new").exists(), kept, "{choice:?}");
        }
    }
}

#[gpui::test]
fn a_background_download_that_fails_leaves_the_button(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "updates-failed");
    shell.update_in(cx, |s, window, cx| s.new_version(release("9.9.9"), window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.update.is_some() && s.update_job.ready.is_none() && !s.updating));
    assert!(!shell.read_with(cx, |s, _| s.told(Tone::Failed, "")), "it says why when asked to update");
}

#[gpui::test]
fn only_telling_downloads_nothing(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "updates-tell");
    shell.update_in(cx, |s, window, cx| {
        s.set_updates(Updates::Tell, window, cx);
        s.new_version(release("9.9.9"), window, cx);
        assert!(s.update.is_some(), "told at once");
    });
    assert!(config::load(config::File::Settings).contains("updates=tell\n"));
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn quitting_installs_what_is_ready_even_when_the_banner_was_closed(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "updates-quit");
    let place = TempDir::new("updates-quit-app");
    shell.update_in(cx, |s, window, cx| s.downloaded(release("9.9.9"), Ok(staged(&place)), window, cx));
    cx.run_until_parked();
    let close = cx.debug_bounds("update-close").unwrap().center();
    cx.simulate_click(close, gpui::Modifiers::none());
    let says = || fs::read_to_string(place.join("Stacks.app/stacks")).unwrap();
    assert!(shell.read_with(cx, |s, _| s.update.is_none()));
    assert_eq!(says(), "old one");
    shell.update(cx, |s, _| s.install_at_quit());
    assert_eq!(says(), "new one");
}
