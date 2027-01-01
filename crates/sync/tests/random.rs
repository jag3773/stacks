//! Devices that do anything in any order, with a network and a power that fail: in the end all agree, and every text
//! someone wrote last is somewhere.

mod common;

use std::sync::{Arc, Mutex};

use common::{Device, converge};
use futures::executor::block_on;
use sync::{
    BucketError,
    engine::Ask,
    testing::{Fault, MemoryBucket},
};

/// A small generator: the same seed plays the same story.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

/// Two of them are files where others need a folder.
const NAMES: [&str; 8] = ["a.md", "b.md", "Sub/a.md", "Sub/c.png", "d.txt", "e.bin", "Sub", "d.txt/in.md"];

/// Folders and files that differ by their letters.
const LETTERS: [&str; 8] = ["n/a.md", "N/a.md", "n/s/b.md", "N/s/b.md", "N/S/b.md", "n/c.md", "N/c.md", "n/C.md"];

/// The same file for a disk that ignores letters.
fn twin(device: &Device, name: &str) -> Option<String> {
    device.folder.names().into_iter().find(|other| other.to_lowercase() == name.to_lowercase())
}

/// A disk has room for this name: no file has that of its folder, and no folder its own.
fn fits(device: &Device, name: &str) -> bool {
    let within = |a: &str, b: &str| a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'));
    !device.folder.names().iter().any(|other| within(other, name) || within(name, other))
}

/// Every text is written once. It may be missing at the end only if someone who had it in front of them wrote over it or
/// deleted it: what the engine does is no excuse.
#[derive(Default)]
struct Told {
    written: Vec<String>,
    given_up: Vec<Vec<u8>>,
}

impl Told {
    fn write(&mut self, device: &Device, name: &str, text: String) {
        if !fits(device, name) {
            return;
        }
        self.given_up.extend(device.folder.read(name));
        if device.folder.has_one_case() {
            self.given_up.extend(twin(device, name).and_then(|twin| device.folder.read(&twin)));
        }
        device.write(name, &text);
        self.written.push(text);
    }
}

/// `one_case`: the first device has a disk that ignores letters.
fn play(seed: u64, names: [&'static str; 8], one_case: bool) {
    let mut dice = Dice(seed * 0x9E37_79B9 + 1);
    let desk = Device::first(&MemoryBucket::new());
    let (lap, tab) = (Device::join(&desk, "lap", 2), Device::join(&desk, "tab", 3));
    let devices = [if one_case { lap.with_one_case() } else { lap }, tab, desk];
    let told = Arc::new(Mutex::new(Told::default()));
    for turn in 0..60 {
        let who = dice.roll(devices.len());
        let (device, name) = (&devices[who], names[dice.roll(names.len())]);
        device.clock.advance(5_000);
        match dice.roll(10) {
            0..=3 => {
                told.lock().unwrap().write(device, name, format!("text {seed} {turn}\n"));
            }
            // Never the last one: an empty folder asks the user first.
            4 if device.folder.names().len() > 1 => {
                told.lock().unwrap().given_up.extend(device.folder.read(name));
                device.folder.remove(name);
            }
            5 => {
                let to = names[dice.roll(names.len())];
                let clash = device.folder.has_one_case() && twin(device, to).is_some();
                let free = device.folder.read(to).is_none() && fits(device, to) && !clash;
                if device.folder.read(name).is_some() && free {
                    device.folder.move_file(name, to);
                }
            }
            6 => {
                device.power.cut_after(dice.roll(12));
                let _ = device.try_pass();
                device.power.restore();
            }
            7 => {
                // One that passes, and is tried again; and one that ends the pass.
                let why = || BucketError::Other("the line was cut".into());
                let fault = match dice.roll(4) {
                    0 => Fault::Before(BucketError::Timeout),
                    1 => Fault::After(BucketError::Timeout),
                    2 => Fault::Before(why()),
                    _ => Fault::After(why()),
                };
                device.bucket.fault(device.bucket.calls() + 1 + dice.roll(6), fault);
                let _ = device.try_pass();
                device.bucket.mend();
            }
            8 if dice.roll(4) == 0 => device.state.forget_everything(),
            // In the middle of a pass, another device makes its own, or the user of this one types.
            8 => {
                let call = device.bucket.calls() + 1 + dice.roll(6);
                if dice.roll(3) == 0 {
                    let (told, device) = (told.clone(), device.clone());
                    let text = format!("text {seed} {turn}\n");
                    let write = move || told.lock().unwrap().write(&device, name, text);
                    devices[who].bucket.meanwhile(call, write);
                } else {
                    let other = devices[(who + 1 + dice.roll(2)) % 3].clone();
                    device.bucket.meanwhile(call, move || drop(other.try_pass()));
                }
                device.try_pass().unwrap();
                device.bucket.mend();
            }
            // A program that stays open, and mostly reads the log only.
            _ if dice.roll(2) == 0 => {
                let mut engine = device.engine();
                for ask in [Ask::everything(), Ask::some(Vec::new()), Ask::some(Vec::new())] {
                    block_on(engine.pass(&ask)).unwrap();
                    drop(devices[(who + 1) % 3].try_pass());
                }
            }
            _ => {
                device.try_pass().unwrap();
            }
        }
    }
    if one_case {
        for device in devices.iter().cycle().take(18) {
            device.try_pass().unwrap();
        }
        // One disk cannot hold two names the others tell apart.
        let names = devices[2].folder.names();
        let keys: std::collections::HashSet<String> = names.iter().map(|name| name.to_lowercase()).collect();
        let folders = |name: &String| name.match_indices('/').map(|(at, _)| name[..at].to_owned()).collect::<Vec<_>>();
        let spelled: std::collections::HashSet<_> = names.iter().flat_map(folders).collect();
        let folded: std::collections::HashSet<_> = spelled.iter().map(|folder| folder.to_lowercase()).collect();
        if keys.len() == names.len() && spelled.len() == folded.len() {
            assert_eq!(devices[0].folder.files(), devices[2].folder.files(), "seed {seed}");
        }
        assert_eq!(devices[1].folder.files(), devices[2].folder.files(), "seed {seed}");
    } else {
        converge(&[&devices[0], &devices[1], &devices[2]]);
    }
    let told = told.lock().unwrap();
    let mut kept: Vec<Vec<u8>> =
        devices.iter().flat_map(|d| d.folder.files().into_values()).chain(told.given_up.iter().cloned()).collect();
    // What the engine moved to a trash can be taken back from there. What it wrote over was in the log, and had come
    // from there or gone there first: the one who wrote next had it in front of them.
    for device in &devices {
        kept.extend(device.folder.trashed().into_iter().map(|(_, bytes)| bytes));
    }
    for text in &told.written {
        let found = kept.iter().any(|b| b.windows(text.len()).any(|w| w == text.as_bytes()));
        assert!(found, "seed {seed}: {text:?} is nowhere");
    }
}

/// `SYNC_STORIES=1000..3000` plays others, for a longer look.
fn seeds() -> std::ops::RangeInclusive<u64> {
    let asked = std::env::var("SYNC_STORIES").ok();
    let (from, to) = asked.as_deref().and_then(|range| range.split_once("..")).unwrap_or(("1", "60"));
    from.parse().unwrap()..=to.parse().unwrap()
}

#[test]
fn no_text_is_lost_on_a_disk_that_ignores_letters() {
    for seed in seeds() {
        play(seed, LETTERS, true);
    }
}

#[test]
fn any_story_ends_with_the_same_files_and_nothing_lost() {
    for seed in seeds() {
        play(seed, NAMES, false);
    }
}
