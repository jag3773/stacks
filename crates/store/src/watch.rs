//! What changes in a vault while the app runs, as paths for `Index::apply`. Every folder the scan goes in
//! is watched and no other, and one that cannot be watched does not stop the rest.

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

/// Changes that come together are told together: a save is several events, a `git pull` thousands.
const QUIET: Duration = Duration::from_millis(60);
/// Changes that never stop are still told.
const LONGEST: Duration = Duration::from_millis(500);

/// What the watcher saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// These files or folders were created, changed or removed: for `Index::apply`, but for those of `also`.
    Paths(Vec<VaultPath>),
    /// The system lost events: only `Index::refresh` tells what changed.
    Lost,
}

/// The watch on a vault: dropping it stops it.
pub struct Watch {
    stop: Sender<Message>,
    missed: Arc<AtomicUsize>,
}

enum Message {
    Event(notify::Result<Event>),
    Stop,
}

impl Watch {
    /// How many folders the system refused to watch (a permission, or its limit): when there are any, a
    /// slow `Index::refresh` now and then finds what happens there.
    pub fn missed(&self) -> usize {
        self.missed.load(Ordering::Relaxed)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.send(Message::Stop).ok();
    }
}

/// Watches `vault` and tells `tell`, on a thread of its own. Returns once the vault is watched: a change
/// made after that is seen. `None` if the system watches nothing here (a network folder): refresh at
/// intervals.
///
/// A folder outside the vault, reached through a link, is watched on Linux only.
///
/// `also`: files the scan leaves out that are told too (the library's settings, in a hidden folder at the top of
/// the vault). They are not for the index.
pub fn watch(vault: &Vault, also: &[VaultPath], tell: impl Fn(Seen) + Send + 'static) -> Option<Watch> {
    let (sender, events) = mpsc::channel();
    let on_event = sender.clone();
    let mut watcher = notify::recommended_watcher(move |event| {
        on_event.send(Message::Event(event)).ok();
    })
    .ok()?;
    let missed = Arc::new(AtomicUsize::new(0));
    // Linux watches one folder at a time. Asked for a whole tree, it gives up at the first that refuses.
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

    /// Adds the paths of an event that matter to the index. False if events were lost.
    fn take(&mut self, event: notify::Result<Event>, paths: &mut BTreeSet<VaultPath>) -> bool {
        let Ok(event) = event else { return false };
        if event.need_rescan() {
            return false;
        }
        if event.kind.is_access() {
            return true;
        }
        for disk in &event.paths {
            // A name that is no path of the vault is not in the index either.
            let Some(path) = self.vault.relative(disk) else { continue };
            let folder = self.is_folder(disk);
            if self.also.contains(&path) {
                paths.insert(path);
                continue;
            }
            // Their folder was just made, or came back.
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
            // A new folder, or one that came back: what was put in it before it is watched is found by
            // reading the folder.
            if folder && (!event.kind.is_modify() || is_rename(&event)) {
                self.add(disk);
                self.add_inside(&path, disk);
            }
            paths.insert(path);
        }
        true
    }

    /// A link to a folder counts as one where links are followed: not for sync.
    fn is_folder(&self, disk: &Path) -> bool {
        match self.vault.policy().sync {
            Some(_) => disk.symlink_metadata().is_ok_and(|meta| meta.is_dir()),
            None => disk.is_dir(),
        }
    }

    fn matters(&self, path: &VaultPath, folder: bool) -> bool {
        // What is gone is judged as a folder: only its place counts.
        let info = EntryInfo { path, folder, size: 0, outside_root: false, other_device: false };
        self.vault.policy().judge(&info) != Verdict::Skip
    }

    fn add(&mut self, folder: &Path) {
        if self.by_folder && self.watcher.watch(folder, RecursiveMode::NonRecursive).is_err() {
            self.missed.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Watches the folders inside `folder`, which is at `disk`.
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
