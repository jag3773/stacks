//! The pictures of the vault that the app has read. gpui keeps each one by its path for as long as the app runs: one that
//! another program rewrites would show as it first was.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use gpui::{App, Global, ImgResourceLoader, Resource};

/// The date and the size of a file; `None`: it is not there.
type Stamp = Option<(SystemTime, u64)>;

#[derive(Default)]
struct Seen {
    /// The date and the size each picture had when it was first asked for, or last looked at.
    files: HashMap<PathBuf, Stamp>,
    /// How many times some were found changed.
    changes: u64,
    /// Their files are being looked at, in the background.
    looking: bool,
    /// Something changed since that look began: another follows.
    again: bool,
}

impl Global for Seen {}

fn stamp(path: &Path) -> Stamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// To say of a picture before gpui is asked for it: a change made while it is read is then found too.
pub fn seen(path: &Path, cx: &mut App) {
    let seen = &mut cx.default_global::<Seen>().files;
    if seen.len() < MOST && !seen.contains_key(path) {
        seen.insert(path.to_path_buf(), stamp(path));
    }
}

/// How many are followed at most.
// ponytail: past it, a picture shows as it was first read until the vault is opened again; the oldest would leave the
// list if vaults ever show that many.
pub const MOST: usize = 4096;

/// How many pictures are followed, for a test.
#[cfg(test)]
pub fn followed(cx: &App) -> usize {
    cx.try_global::<Seen>().map_or(0, |seen| seen.files.len())
}

/// Counts the changes found: what was drawn before the last one is drawn again.
pub fn changes(cx: &App) -> u64 {
    cx.try_global::<Seen>().map_or(0, |seen| seen.changes)
}

/// Something changed in the vault: the pictures whose file is no longer the same are read again. The files are looked at
/// in the background, one look at a time.
pub fn follow(cx: &mut App) {
    let seen = cx.default_global::<Seen>();
    if seen.files.is_empty() {
        return;
    }
    if std::mem::replace(&mut seen.looking, true) {
        seen.again = true;
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            let files = cx.update(|cx| {
                let seen = cx.global_mut::<Seen>();
                seen.again = false;
                seen.files.iter().map(|(path, was)| (path.clone(), *was)).collect::<Vec<_>>()
            });
            let look = async move {
                let now = files.into_iter().map(|(path, was)| (stamp(&path), path, was));
                now.filter(|(now, _, was)| now != was).collect::<Vec<_>>()
            };
            let changed = cx.background_executor().spawn(look).await;
            let again = cx.update(|cx| {
                read_again(changed, cx);
                let seen = cx.global_mut::<Seen>();
                seen.looking = seen.again;
                seen.again
            });
            if !again {
                return;
            }
        }
    })
    .detach();
}

/// `changed`: what the file of each is now, and what it was.
fn read_again(changed: Vec<(Stamp, PathBuf, Stamp)>, cx: &mut App) {
    let seen = cx.global_mut::<Seen>();
    // Those of a vault that was left meanwhile are no longer there.
    let ours = |(now, path, was): (Stamp, PathBuf, Stamp)| {
        let known = seen.files.get_mut(&path).filter(|known| **known == was)?;
        *known = now;
        Some(path)
    };
    let changed: Vec<PathBuf> = changed.into_iter().filter_map(ours).collect();
    if changed.is_empty() {
        return;
    }
    seen.changes += 1;
    drop_read(&changed, cx);
    cx.refresh_windows();
}

/// The vault was left: its pictures are no longer looked at, and are read anew if it is opened again.
pub fn forget(cx: &mut App) {
    let files = std::mem::take(&mut cx.default_global::<Seen>().files);
    drop_read(&files.into_keys().collect::<Vec<_>>(), cx);
}

/// Takes what gpui read of these files out of its memory.
fn drop_read(files: &[PathBuf], cx: &mut App) {
    // An SVG is drawn by the app, not read by gpui.
    for path in files.iter().filter(|path| path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("svg"))) {
        let source = Resource::Path(path.clone().into());
        // Its place on the graphics card goes with it.
        if let Some(Ok(old)) = cx.fetch_asset::<ImgResourceLoader>(&source) {
            cx.drop_image(old, None);
        }
        cx.remove_asset::<ImgResourceLoader>(&source);
    }
}
