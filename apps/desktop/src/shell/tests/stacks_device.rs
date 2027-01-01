//! Another device of a synced vault, for the tests of the window: an engine on a folder, with its keys in memory. Two
//! vaults of one program would share the file of keys.

use ::sync::{
    bucket::s3::Place,
    engine::{Ask, Doors, Engine, begin},
    pairing::{Invitation, Joining},
    testing::{MemoryKeys, MemoryState},
};
use futures::executor::block_on;
use logic::sync::filter::Rules;
use replica::{FolderBucket, SystemChance, SystemClock, VaultFolder};

use super::*;

pub(in crate::shell) type Cx = gpui::VisualTestContext;

pub(in crate::shell) fn place(bucket: &Path) -> Place {
    Place { endpoint: format!("file:{}", bucket.display()), bucket: String::new(), region: "auto".into() }
}

pub(in crate::shell) struct Device {
    pub root: PathBuf,
    bucket: PathBuf,
    pub engine: Engine,
}

fn doors(root: &Path, bucket: &Path) -> Doors {
    fs::create_dir_all(root).unwrap();
    Doors {
        folder: Arc::new(VaultFolder::open(root).unwrap()),
        bucket: Arc::new(FolderBucket::open(bucket).unwrap()),
        keys: Arc::new(MemoryKeys::new()),
        clock: Arc::new(SystemClock),
        chance: Arc::new(SystemChance),
    }
}

impl Device {
    /// The first one of a vault.
    pub fn first(root: &Path, bucket: &Path) -> Device {
        fs::create_dir_all(bucket).unwrap();
        let doors = doors(root, bucket);
        let secrets = block_on(begin(&doors, "Ordinateur", "", "")).unwrap();
        Device::with(doors, secrets, root, bucket)
    }

    fn with(doors: Doors, secrets: ::sync::Secrets, root: &Path, bucket: &Path) -> Device {
        let rules = Rules::parse(Rules::defaults()).unwrap();
        let engine = Engine::open(doors, Box::new(MemoryState::new()), secrets, rules).unwrap();
        Device { root: root.to_path_buf(), bucket: bucket.to_path_buf(), engine }
    }

    /// Uses the code another device shows.
    pub fn ask(code: &str, name: &str, bucket: &Path) -> Joining {
        let invitation = Invitation::parse(code, &SystemClock).unwrap();
        block_on(Joining::ask(invitation, name, &FolderBucket::open(bucket).unwrap(), &SystemChance)).unwrap()
    }

    /// Once let in.
    pub fn joined(joining: &Joining, root: &Path, bucket: &Path) -> Device {
        let doors = doors(root, bucket);
        let secrets = block_on(joining.granted(&*doors.bucket, &SystemClock)).unwrap().expect("let in");
        Device::with(doors, secrets, root, bucket)
    }

    pub fn invite(&self) -> Invitation {
        self.engine.invite(place(&self.bucket), None).unwrap()
    }

    /// The window may write at the same moment: then it is done again.
    pub fn pass(&mut self) {
        block_on(self.engine.pass(&Ask::everything())).unwrap();
    }

    pub fn write(&self, name: &str, text: &str) {
        fs::write(self.root.join(name), text).unwrap();
    }

    pub fn text(&self, name: &str) -> String {
        fs::read_to_string(self.root.join(name)).unwrap_or_default()
    }
}

/// Waits for what other threads do: real time and the window's go on together. False after about thirty seconds.
pub(in crate::shell) fn until(cx: &mut Cx, mut done: impl FnMut(&mut Cx) -> bool) -> bool {
    for _ in 0..600 {
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if done(cx) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

pub(in crate::shell) fn shown(cx: &mut Cx, id: &'static str) -> bool {
    cx.debug_bounds(id).is_some()
}

pub(in crate::shell) fn click(cx: &mut Cx, id: &'static str) {
    settle(cx);
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not shown")).center();
    cx.simulate_click(at, gpui::Modifiers::default());
    settle(cx);
}

/// What sync says of itself, for the message of a failure.
pub(in crate::shell) fn said(shell: &Entity<Shell>, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, _| {
        let toasts: Vec<_> = s.toasts.iter().map(|t| t.text.to_string()).collect();
        format!("{:?} {toasts:?}", s.stacks_said())
    })
}

pub(in crate::shell) fn up_to_date(shell: &Entity<Shell>, cx: &mut Cx) {
    let good = |cx: &mut Cx| shell.read_with(cx, |s, _| s.stacks_said().is_some_and(|said| said.text == "À jour"));
    assert!(until(cx, good), "{}", said(shell, cx));
}

/// Sets sync up for the open vault, without the form.
pub(in crate::shell) fn set_up(shell: &Entity<Shell>, root: &Path, bucket: &Path, cx: &mut Cx) {
    fs::create_dir_all(bucket).unwrap();
    let wish = sync_setup::wish(root, "Portable".into(), false);
    replica::setup::create(&wish, place(bucket), "", "").unwrap();
    shell.update_in(cx, |s, window, cx| s.open_stacks(window, cx));
    up_to_date(shell, cx);
}

/// Opens a vault in the folder of the test, beside what the app keeps for itself: sync refuses a vault that holds that.
pub(in crate::shell) fn vault(shell: &Entity<Shell>, lab: &Path, cx: &mut Cx) -> PathBuf {
    let root = lab.join("coffre");
    fs::create_dir_all(&root).unwrap();
    shell.update_in(cx, |s, window, cx| s.set_vault(root.clone(), window, cx));
    settle(cx);
    root
}
