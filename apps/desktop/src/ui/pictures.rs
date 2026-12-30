//! The pictures of the vault that the app has read. gpui keeps each one by its path for as long as the app runs: one that
//! another program rewrites would show as it first was. So each is followed here from before it is read, and what is
//! no longer followed leaves the memory of gpui too.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

use gpui::{App, Global, ImgResourceLoader, Resource};

/// The date and the size of a file; `None`: it is not there.
type Stamp = Option<(SystemTime, u64)>;

struct Picture {
    /// The date and the size it had when it was first asked for, or last looked at.
    stamp: Stamp,
    /// Its last asking, among all of them.
    asked: u64,
}

/// Says which pictures the tabs show by themselves.
type Alone = Rc<dyn Fn(&App) -> Vec<PathBuf>>;

#[derive(Default)]
struct Seen {
    files: HashMap<PathBuf, Picture>,
    /// Those asked for once, by `seen_alone`, and drawn since.
    alone: Option<Alone>,
    /// How many times a picture was asked for.
    asks: u64,
    /// What it was when the drawing under way began, if one asked for a picture.
    drawing: Option<u64>,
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
    let seen = cx.default_global::<Seen>();
    let first = seen.drawing.is_none();
    seen.drawing.get_or_insert(seen.asks);
    seen.asks += 1;
    let asked = seen.asks;
    match seen.files.get_mut(path) {
        Some(picture) => picture.asked = asked,
        None => _ = seen.files.insert(path.to_path_buf(), Picture { stamp: stamp(path), asked }),
    }
    if first {
        // Once it is drawn: a window being drawn cannot let go of a picture.
        cx.defer(let_go);
    }
}

/// The same, of a picture that a tab shows by itself. It is said when it opens, not each time it is drawn: those that
/// `alone` gives are still shown, and are not let go.
pub fn seen_alone(path: &Path, alone: impl Fn(&App) -> Vec<PathBuf> + 'static, cx: &mut App) {
    cx.default_global::<Seen>().alone = Some(Rc::new(alone));
    seen(path, cx);
}

/// How many are followed at most. A drawing that asks for more by itself keeps them all until the next: they would push
/// each other out, and be read again, without end.
// ponytail: one let go while a note that is not laid out again still shows it stays there as it was until the note is;
// what is on screen would be kept if anyone ever leaves a note open beside that many others.
pub const MOST: usize = 4096;

/// Past the most, those asked for the longest ago are no longer followed, except in a tab of their own. They are read
/// anew if they are shown again.
fn let_go(cx: &mut App) {
    let seen = cx.global_mut::<Seen>();
    let began = seen.drawing.take().unwrap_or(seen.asks);
    let over = seen.files.len().saturating_sub(MOST);
    if over == 0 {
        return;
    }
    let alone = seen.alone.clone().map_or_else(Vec::new, |alone| alone(cx));
    let seen = cx.global_mut::<Seen>();
    let before = seen.files.iter().filter(|(path, picture)| picture.asked <= began && !alone.contains(path));
    let mut old: Vec<_> = before.map(|(path, picture)| (picture.asked, path.clone())).collect();
    old.sort_unstable();
    let old: Vec<PathBuf> = old.into_iter().take(over).map(|(_, path)| path).collect();
    for path in &old {
        seen.files.remove(path);
    }
    drop_read(&old, cx);
}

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
                seen.files.iter().map(|(path, was)| (path.clone(), was.stamp)).collect::<Vec<_>>()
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
        let known = seen.files.get_mut(&path).filter(|known| known.stamp == was)?;
        known.stamp = now;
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
