use std::{
    collections::BTreeSet,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use logic::path::VaultPath;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::{
    files::Vault,
    policy::{EntryInfo, Verdict},
    walk::walk_from,
};

const QUIET: Duration = Duration::from_millis(60);
const LONGEST: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Paths(Vec<VaultPath>),
    Lost,
}

pub struct Watch {
    stop: Sender<Message>,
    missed: Arc<AtomicUsize>,
}

enum Message {
    Event(notify::Result<Event>),
    Stop,
}

impl Watch {
    pub fn missed(&self) -> usize {
        self.missed.load(Ordering::Relaxed)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.send(Message::Stop).ok();
    }
}

pub fn watch(vault: &Vault, also: &[VaultPath], tell: impl Fn(Seen) + Send + 'static) -> Option<Watch> {
    let (sender, events) = mpsc::channel();
    let on_event = sender.clone();
    let mut watcher = notify::recommended_watcher(move |event| {
        on_event.send(Message::Event(event)).ok();
    })
    .ok()?;
    let missed = Arc::new(AtomicUsize::new(0));
    let by_folder = cfg!(target_os = "linux");
    let mode = if by_folder { RecursiveMode::NonRecursive } else { RecursiveMode::Recursive };
    watcher.watch(vault.root(), mode).ok()?;
    let mut watching =
        Watching { vault: vault.clone(), watcher, missed: missed.clone(), by_folder, also: also.to_vec() };
    watching.add_inside(&VaultPath::root(), vault.root());
    let aside: BTreeSet<VaultPath> = also.iter().map(VaultPath::parent).filter(|folder| !folder.is_root()).collect();
    for disk in aside.iter().map(|folder| vault.absolute(folder)).filter(|disk| disk.is_dir()) {
        watching.add(&disk);
    }
    std::thread::Builder::new().name("vault watch".into()).spawn(move || watching.run(&events, tell)).ok()?;
    Some(Watch { stop: sender, missed })
}

struct Watching {
    vault: Vault,
    watcher: RecommendedWatcher,
    missed: Arc<AtomicUsize>,
    by_folder: bool,
    also: Vec<VaultPath>,
}

impl Watching {
    fn run(mut self, events: &Receiver<Message>, tell: impl Fn(Seen)) {
        while let Ok(Message::Event(first)) = events.recv() {
            let start = Instant::now();
            let (mut paths, mut lost) = (BTreeSet::new(), false);
            let mut next = Some(first);
            while let Some(event) = next {
                lost |= !self.take(event, &mut paths);
                next = match events.recv_timeout(QUIET.min(LONGEST.saturating_sub(start.elapsed()))) {
                    Ok(Message::Event(event)) => Some(event),
                    Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => None,
                };
            }
            if lost {
                tell(Seen::Lost);
            } else if !paths.is_empty() {
                tell(Seen::Paths(paths.into_iter().collect()));
            }
        }
    }

    fn take(&mut self, event: notify::Result<Event>, paths: &mut BTreeSet<VaultPath>) -> bool {
        let Ok(event) = event else { return false };
        if event.need_rescan() {
            return false;
        }
        if event.kind.is_access() {
            return true;
        }
        for disk in &event.paths {
            let Some(path) = self.vault.relative(disk) else { continue };
            let folder = self.is_folder(disk);
            if self.also.contains(&path) {
                paths.insert(path);
                continue;
            }
            if folder && (!event.kind.is_modify() || is_rename(&event)) {
                let inside: Vec<VaultPath> = self.also.iter().filter(|file| file.parent() == path).cloned().collect();
                if !inside.is_empty() {
                    self.add(disk);
                    paths.extend(inside.into_iter().filter(|file| self.vault.exists(file)));
                }
            }
            if !self.matters(&path, folder || !disk.exists()) {
                continue;
            }
            if folder && (!event.kind.is_modify() || is_rename(&event)) {
                self.add(disk);
                self.add_inside(&path, disk);
            }
            paths.insert(path);
        }
        true
    }

    fn is_folder(&self, disk: &Path) -> bool {
        match self.vault.policy().sync {
            Some(_) => disk.symlink_metadata().is_ok_and(|meta| meta.is_dir()),
            None => disk.is_dir(),
        }
    }

    fn matters(&self, path: &VaultPath, folder: bool) -> bool {
        let info = EntryInfo { path, folder, size: 0, outside_root: false, other_device: false };
        self.vault.policy().judge(&info) != Verdict::Skip
    }

    fn add(&mut self, folder: &Path) {
        if self.by_folder && self.watcher.watch(folder, RecursiveMode::NonRecursive).is_err() {
            self.missed.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn add_inside(&mut self, folder: &VaultPath, disk: &Path) {
        if !self.by_folder {
            return;
        }
        let vault = self.vault.clone();
        walk_from(vault.root(), folder, disk, vault.policy(), &mut |batch| {
            for entry in batch.iter().filter(|entry| entry.folder) {
                self.add(&entry.disk);
            }
        });
    }
}

fn is_rename(event: &Event) -> bool {
    matches!(event.kind, notify::EventKind::Modify(notify::event::ModifyKind::Name(_)))
}
