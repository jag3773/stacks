//! The pictures the app has read. gpui keeps each one by its path for as long as the app runs: one that another program
//! rewrites would show as it first was.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use gpui::{App, Global, ImgResourceLoader, Resource};

#[derive(Default)]
struct Seen {
    /// The date and the size each picture had when it was first asked for; `None`: it was not there.
    files: HashMap<PathBuf, Option<(SystemTime, u64)>>,
    /// How many times some were found changed.
    changes: u64,
}

impl Global for Seen {}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// To say of a picture before gpui is asked for it: a change made while it is read is then found too.
pub fn seen(path: &Path, cx: &mut App) {
    let seen = &mut cx.default_global::<Seen>().files;
    if !seen.contains_key(path) {
        seen.insert(path.to_path_buf(), stamp(path));
    }
}

/// Counts the changes found: what was drawn before the last one is drawn again.
pub fn changes(cx: &App) -> u64 {
    cx.try_global::<Seen>().map_or(0, |seen| seen.changes)
}

/// Something changed in the vault: the pictures whose file is no longer the same are read again.
// ponytail: one look at each picture shown since the launch, on the UI thread; aside if a vault shows thousands.
pub fn follow(cx: &mut App) {
    let changed = |(path, was): (&PathBuf, &mut Option<(SystemTime, u64)>)| {
        let now = stamp(path);
        (*was != now).then(|| {
            *was = now;
            path.clone()
        })
    };
    let changed: Vec<PathBuf> = cx.default_global::<Seen>().files.iter_mut().filter_map(changed).collect();
    if changed.is_empty() {
        return;
    }
    cx.global_mut::<Seen>().changes += 1;
    // An SVG is drawn by the app, not read by gpui.
    for path in changed.iter().filter(|path| path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("svg"))) {
        let source = Resource::Path(path.clone().into());
        // Its place on the graphics card goes with it.
        if let Some(Ok(old)) = cx.fetch_asset::<ImgResourceLoader>(&source) {
            cx.drop_image(old, None);
        }
        cx.remove_asset::<ImgResourceLoader>(&source);
    }
    cx.refresh_windows();
}
