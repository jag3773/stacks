use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

use gpui::{App, Global, ImgResourceLoader, Resource};

type Stamp = Option<(SystemTime, u64)>;

struct Picture {
    stamp: Stamp,
    asked: u64,
}

type Alone = Rc<dyn Fn(&App) -> Vec<PathBuf>>;

#[derive(Default)]
struct Seen {
    files: HashMap<PathBuf, Picture>,
    alone: Option<Alone>,
    asks: u64,
    drawing: Option<u64>,
    changes: u64,
    looking: bool,
    again: bool,
}

impl Global for Seen {}

fn stamp(path: &Path) -> Stamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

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
        cx.defer(let_go);
    }
}

pub fn seen_alone(path: &Path, alone: impl Fn(&App) -> Vec<PathBuf> + 'static, cx: &mut App) {
    cx.default_global::<Seen>().alone = Some(Rc::new(alone));
    seen(path, cx);
}

pub const MOST: usize = 4096;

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

#[cfg(test)]
pub fn followed(cx: &App) -> usize {
    cx.try_global::<Seen>().map_or(0, |seen| seen.files.len())
}

pub fn changes(cx: &App) -> u64 {
    cx.try_global::<Seen>().map_or(0, |seen| seen.changes)
}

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

fn read_again(changed: Vec<(Stamp, PathBuf, Stamp)>, cx: &mut App) {
    let seen = cx.global_mut::<Seen>();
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

pub fn forget(cx: &mut App) {
    let files = std::mem::take(&mut cx.default_global::<Seen>().files);
    drop_read(&files.into_keys().collect::<Vec<_>>(), cx);
}

fn drop_read(files: &[PathBuf], cx: &mut App) {
    for path in files.iter().filter(|path| path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("svg"))) {
        let source = Resource::Path(path.clone().into());
        if let Some(Ok(old)) = cx.fetch_asset::<ImgResourceLoader>(&source) {
            cx.drop_image(old, None);
        }
        cx.remove_asset::<ImgResourceLoader>(&source);
    }
}
