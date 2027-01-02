use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use platform::signal::Signal;

use logic::{lang::tr, markdown, note::Note};

use crate::{
    files::write_over,
    fs::{rename_new, respell, same_file},
};

pub fn default_vault() -> Option<PathBuf> {
    let home = platform::config::home()?;
    let documents = home.join("Documents");
    Some(if documents.is_dir() { documents } else { home }.join("Notes"))
}

pub fn shown(path: &Path) -> String {
    let home = platform::config::home();
    match home.as_deref().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if !cfg!(windows) => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

pub use logic::files::*;
pub use platform::atomic::*;

pub use crate::trash::{origins, restore, trash, trashed};

pub fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

const TEMPLATE_DIRS: [&str; 2] = ["templates", "modeles"];

fn is_template_dir(name: &str) -> bool {
    let name = logic::lang::fold(name);
    TEMPLATE_DIRS.contains(&name.as_str())
}

pub fn template_dir(root: &Path, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .find(|d| d.parent() == Some(root) && d.file_name().is_some_and(|n| is_template_dir(&n.to_string_lossy())))
        .cloned()
}

pub fn in_templates(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    let mut parts = rel.components();
    parts.next_back().is_some()
        && parts.next().is_some_and(|first| is_template_dir(&first.as_os_str().to_string_lossy()))
}

pub fn daily_template(templates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let named: Vec<(PathBuf, String)> = templates
        .into_iter()
        .map(|path| {
            let name = stem(&path);
            (path, name)
        })
        .collect();
    logic::daily::pick(named.iter().map(|(path, name)| (path.clone(), name.as_str())))
}

pub fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

fn first_visit(visited: &mut HashSet<PathBuf>, dir: &Path) -> bool {
    visited.insert(fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()))
}

fn is_dir(entry: &fs::DirEntry) -> bool {
    entry.file_type().is_ok_and(|kind| kind.is_dir() || (kind.is_symlink() && entry.path().is_dir()))
}

fn plain_file(entry: &fs::DirEntry) -> Option<fs::Metadata> {
    let kind = entry.file_type().ok()?;
    if !(kind.is_file() || kind.is_symlink()) {
        return None;
    }
    let meta = if kind.is_symlink() { fs::metadata(entry.path()) } else { entry.metadata() };
    meta.ok().filter(|meta| meta.is_file())
}

pub fn fingerprint(root: &Path) -> u64 {
    let mut seen = Vec::new();
    let mut visited = HashSet::new();
    first_visit(&mut visited, root);
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if is_dir(&entry) {
                if first_visit(&mut visited, &path) {
                    seen.push((path.clone(), None));
                    dirs.push(path);
                }
            } else if (path.extension().is_some_and(|e| e == "md") || is_file_shown(&path))
                && let Some(meta) = plain_file(&entry)
            {
                seen.push((path, meta.modified().ok()));
            }
        }
    }
    seen.sort();
    let mut hasher = DefaultHasher::new();
    seen.hash(&mut hasher);
    hasher.finish()
}

fn matters(root: &Path, event: &Event) -> bool {
    let hidden = |path: &PathBuf| {
        path.strip_prefix(root)
            .is_ok_and(|rel| rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')))
    };
    !event.kind.is_access() && (event.paths.is_empty() || !event.paths.iter().all(hidden))
}

pub type Watching = RecommendedWatcher;

pub fn watch(root: &Path, changed: Arc<Signal>) -> Option<Watching> {
    let base = root.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if event.map_or(true, |e| matters(&base, &e)) {
            changed.raise();
        }
    })
    .ok()?;
    watcher.watch(root, RecursiveMode::Recursive).ok()?;
    Some(watcher)
}

pub fn rescan(root: &Path, known: &[Note]) -> (Vec<Note>, Vec<PathBuf>, Vec<PathBuf>) {
    let (notes, dirs, images, _) = rescan_full(root, known);
    (notes, dirs, images)
}

pub type Unreadable = Vec<(PathBuf, io::ErrorKind)>;

pub fn rescan_full(root: &Path, known: &[Note]) -> (Vec<Note>, Vec<PathBuf>, Vec<PathBuf>, Unreadable) {
    let mut unreadable = Vec::new();
    let known: HashMap<&Path, &Note> = known.iter().map(|n| (n.path.as_path(), n)).collect();
    let mut files = Vec::new();
    let mut images = Vec::new();
    let mut found = Vec::new();
    let mut visited = HashSet::new();
    first_visit(&mut visited, root);
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                unreadable.push((dir, e.kind()));
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if is_dir(&entry) {
                if first_visit(&mut visited, &path) {
                    found.push(path.clone());
                    dirs.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "md") {
                if let Some(meta) = plain_file(&entry) {
                    files.push((path, meta.modified().unwrap_or(UNIX_EPOCH)));
                }
            } else if is_file_shown(&path) && plain_file(&entry).is_some() {
                images.push(path);
            }
        }
    }
    let mut unread = Vec::new();
    let note = |(path, mtime): &(PathBuf, SystemTime)| {
        let template = in_templates(root, path);
        match known.get(path.as_path()) {
            Some(old) if old.mtime == *mtime && !old.text().unwrap_or_default().is_empty() => {
                let mut note = (*old).clone();
                if template {
                    (note.tags, note.links, note.aliases) = (Arc::from([]), Arc::from([]), Arc::from([]));
                }
                note
            }
            _ => {
                let text = Arc::from(fs::read_to_string(path).unwrap_or_else(|e| {
                    unread.push((path.clone(), e.kind()));
                    String::new()
                }));
                Note::from_text(stem(path), path.clone(), *mtime, text, template)
            }
        }
    };
    let mut notes: Vec<Note> = files.iter().map(note).collect();
    notes.sort_by_key(|note| std::cmp::Reverse(note.mtime));
    unreadable.extend(unread);
    (notes, found, images, unreadable)
}

pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control() && !r#"/\:*?"<>|#^[]"#.contains(*c)).take(80).collect();
    let name = name.trim().trim_matches('.').trim();
    (!name.is_empty()).then(|| name.to_string())
}

pub fn name_taken(dir: &Path, file: &str) -> Option<PathBuf> {
    called(dir, file).next()
}

fn called(dir: &Path, file: &str) -> impl Iterator<Item = PathBuf> + use<> {
    let want = name_key(file);
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter(move |entry| name_key(&entry.file_name().to_string_lossy()) == want).map(|entry| entry.path())
}

pub fn taken_by_other(from: &Path, to: &Path) -> bool {
    let Some((dir, file)) = to.parent().zip(to.file_name()) else { return false };
    called(dir, &file.to_string_lossy()).any(|other| other != from && !same_file(&other, from))
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let taken = || {
        let taken = tr("this name is already taken", "ce nom est déjà pris");
        io::Error::new(io::ErrorKind::AlreadyExists, taken)
    };
    if from == to {
        return Ok(());
    }
    if taken_by_other(from, to) {
        return Err(taken());
    }
    let moved = if same_file(from, to) { respell(from, to) } else { rename_new(from, to) };
    moved.map_err(|e| if e.kind() == io::ErrorKind::AlreadyExists { taken() } else { e })
}

pub fn new_note_text(name: &str) -> String {
    format!("# {name}\n\n")
}

pub fn title_rename(path: &Path, title: &str, synced: bool) -> Option<PathBuf> {
    (synced && stem(path) != title).then(|| path.with_file_name(format!("{title}.md")))
}

pub fn rename_note(path: &Path, name: &str) -> io::Result<PathBuf> {
    let to = path.with_file_name(format!("{name}.md"));
    rename(path, &to)?;
    if let Err(e) = retitle(&to, &stem(path), name) {
        rename(&to, path).ok();
        return Err(e);
    }
    Ok(to)
}

pub fn write_if(path: &Path, was: Option<&str>, text: &str) -> io::Result<bool> {
    write_over(path, was.map(str::as_bytes), text.as_bytes())
}

pub fn rewrite(path: &Path, was: &str, text: &str) -> io::Result<()> {
    if write_if(path, Some(was), text)? {
        return Ok(());
    }
    Err(io::Error::other(tr("it changed on the disk meanwhile", "le fichier a changé entre-temps sur le disque")))
}

pub fn retitle(path: &Path, old: &str, new: &str) -> io::Result<()> {
    let content = fs::read_to_string(path)?;
    let (meta, body) = content.split_at(markdown::front_matter(&content));
    if old == title_of(&content)
        && let Some(first) = body.lines().find(|l| !l.trim().is_empty())
    {
        let hashes = first.trim_start().chars().take_while(|c| *c == '#').count();
        let title = if hashes > 0 { format!("{} {new}", "#".repeat(hashes)) } else { new.to_string() };
        rewrite(path, &content, &format!("{meta}{}", body.replacen(first, &title, 1)))?;
    }
    Ok(())
}

const ICONS: &str = ".stacks-icons";

pub fn remove_if_empty(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| text.trim().is_empty()) && fs::remove_file(path).is_ok()
}

fn read_icons(root: &Path) -> io::Result<(Option<String>, HashMap<PathBuf, String>)> {
    let text = match fs::read_to_string(root.join(ICONS)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        read => read?,
    };
    let icons = text
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(icon, path)| (root.join(path), icon.to_string()))
        .collect();
    Ok((Some(text), icons))
}

pub fn load_icons(root: &Path) -> io::Result<HashMap<PathBuf, String>> {
    read_icons(root).map(|(_, icons)| icons)
}

pub fn change_icons(
    root: &Path,
    act: impl Fn(&mut HashMap<PathBuf, String>) -> bool,
) -> io::Result<HashMap<PathBuf, String>> {
    let line = |(path, icon): (&PathBuf, &String)| {
        let inside = path.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
        Some(format!("{icon}\t{inside}\n"))
    };
    for _ in 0..10 {
        let (was, mut icons) = read_icons(root)?;
        if !act(&mut icons) {
            return Ok(icons);
        }
        let mut lines: Vec<String> = icons.iter().filter_map(line).collect();
        lines.sort();
        if write_if(&root.join(ICONS), was.as_deref(), &lines.concat())? {
            return Ok(icons);
        }
    }
    Err(io::Error::other(tr("it changed on the disk meanwhile", "le fichier a changé entre-temps sur le disque")))
}

pub fn move_icons(icons: &mut HashMap<PathBuf, String>, from: &Path, to: &Path) -> bool {
    if !icons.keys().any(|p| p.starts_with(from)) {
        return false;
    }
    *icons = icons
        .drain()
        .map(|(path, icon)| match path.strip_prefix(from) {
            Ok(rest) if rest.as_os_str().is_empty() => (to.to_path_buf(), icon),
            Ok(rest) => (to.join(rest), icon),
            Err(_) => (path, icon),
        })
        .collect();
    true
}

pub fn relocate_icons(root: &Path, from: &Path, to: &Path) -> io::Result<()> {
    change_icons(root, |icons| move_icons(icons, from, to)).map(drop)
}

pub(crate) fn move_as(path: &Path, dir: &Path, name: &std::ffi::OsStr) -> io::Result<PathBuf> {
    let folder = path.symlink_metadata()?.is_dir();
    loop {
        let free = free_name(dir, name, folder);
        match rename_new(path, &free) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && free.symlink_metadata().is_ok() => continue,
            other => return other.map(|()| free),
        }
    }
}

pub fn title_of(content: &str) -> String {
    let content = &content[markdown::front_matter(content)..];
    let first = content.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    clean_name(first.trim().trim_start_matches('#')).unwrap_or_else(|| tr("Untitled", "Sans titre").to_string())
}

pub fn h1_of(content: &str) -> Option<String> {
    let content = &content[markdown::front_matter(content)..];
    let first = content.lines().find(|l| !l.trim().is_empty())?;
    clean_name(first.trim_start().strip_prefix("# ")?)
}

#[derive(Debug, PartialEq)]
pub struct Imported {
    pub to: PathBuf,
    pub dir: bool,
    pub files: usize,
}

fn free_name(dir: &Path, name: &std::ffi::OsStr, folder: bool) -> PathBuf {
    let as_path = Path::new(name);
    match (folder, as_path.extension()) {
        (false, Some(ext)) => {
            free_path(dir, &as_path.file_stem().unwrap_or(name).to_string_lossy(), &ext.to_string_lossy())
        }
        _ => free_path(dir, &name.to_string_lossy(), ""),
    }
}

fn reserve(dir: &Path, name: &std::ffi::OsStr, folder: bool) -> io::Result<PathBuf> {
    loop {
        let free = free_name(dir, name, folder);
        match if folder { fs::create_dir(&free) } else { fs::File::create_new(&free).map(drop) } {
            Ok(()) => return Ok(free),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

fn copy_into(from: &Path, to: &Path, skipped: &mut usize) -> io::Result<usize> {
    if from.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(from)?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        let mut files = 0;
        for entry in entries {
            let (path, kind) = (entry.path(), entry.file_type()?);
            if entry.file_name().to_string_lossy().starts_with('.')
                || kind.is_symlink()
                || !(kind.is_file() || kind.is_dir())
            {
                *skipped += 1;
                continue;
            }
            let inside = to.join(entry.file_name());
            if kind.is_dir() {
                fs::create_dir(&inside)?;
            }
            files += copy_into(&path, &inside, skipped)?;
        }
        return Ok(files);
    }
    let (part, _) = staging(to)?;
    let copied = fs::copy(from, &part).and_then(|_| fs::rename(&part, to));
    if copied.is_err() {
        let _ = fs::remove_file(&part);
    }
    copied.map(|()| 1)
}

pub fn duplicate(file: &Path) -> io::Result<PathBuf> {
    let twin = reserve(file.parent().unwrap_or(Path::new("")), file.file_name().unwrap_or_default(), false)?;
    let gone = twin == file;
    let copied = if gone { Err(io::ErrorKind::NotFound.into()) } else { copy_into(file, &twin, &mut 0) };
    match copied {
        Ok(_) => Ok(twin),
        Err(e) => {
            let _ = fs::remove_file(&twin);
            Err(e)
        }
    }
}

pub fn import(sources: &[PathBuf], dir: &Path) -> (Vec<Imported>, Vec<String>) {
    let (mut done, mut problems) = (Vec::new(), Vec::new());
    for from in sources {
        let name = from.file_name().unwrap_or_default();
        let kind = from.symlink_metadata();
        let shown = from.display();
        match kind {
            Err(e) => problems.push(format!("{shown} : {e}")),
            Ok(kind) if kind.is_symlink() || !(kind.is_file() || kind.is_dir()) => {
                problems.push(format!("{shown} : not a file or a folder"))
            }
            Ok(_) if name.is_empty() || name.to_string_lossy().starts_with('.') => {
                problems.push(format!("{shown} : hidden"))
            }
            Ok(kind) if kind.is_dir() && dir.starts_with(from) => {
                problems.push(format!("{shown} : a folder cannot be copied into itself"))
            }
            Ok(kind) => {
                let to = match reserve(dir, name, kind.is_dir()) {
                    Ok(to) => to,
                    Err(e) => {
                        problems.push(format!("{shown} : {e}"));
                        continue;
                    }
                };
                let mut skipped = 0;
                match copy_into(from, &to, &mut skipped) {
                    Ok(files) => {
                        if skipped > 0 {
                            problems.push(format!("{shown} : {skipped} hidden or linked items left out"));
                        }
                        done.push(Imported { to, dir: kind.is_dir(), files });
                    }
                    Err(e) => {
                        let _ = if kind.is_dir() { fs::remove_dir_all(&to) } else { fs::remove_file(&to) };
                        problems.push(format!("{shown} : {e}"));
                    }
                }
            }
        }
    }
    (done, problems)
}

pub fn save_image(dir: &Path, extension: &str, bytes: &[u8]) -> io::Result<String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (path, mut file) = create_free(dir, &format!("image-{stamp}"), extension)?;
    if let Err(e) = file.write_all(bytes) {
        let _ = fs::remove_file(&path);
        return Err(e);
    }
    Ok(path.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

pub fn line_ending(text: &str) -> &'static str {
    if text.split_once('\n').is_some_and(|(first, _)| first.ends_with('\r')) { "\r\n" } else { "\n" }
}

pub fn capture(root: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    append_line(root, &root.join(format!("{name}.md")), true, text)
}

pub fn capture_in(
    root: &Path,
    daily: &logic::obsidian::Daily,
    date: (i32, u32, u32),
    text: &str,
) -> io::Result<PathBuf> {
    let at = root.join(format!("{}.md", daily.path(date)));
    if let Some(dir) = at.parent() {
        fs::create_dir_all(dir)?;
    }
    append_line(root, &at, !daily.by_path(), text)
}

fn append_line(root: &Path, at: &Path, anywhere: bool, text: &str) -> io::Result<PathBuf> {
    let (name, file) = (stem(at), at.file_name().unwrap_or_default().to_string_lossy());
    let mut visited = HashSet::new();
    first_visit(&mut visited, root);
    let mut dirs = if anywhere { vec![root.to_path_buf()] } else { Vec::new() };
    let mut found = at.is_file().then(|| at.to_path_buf());
    while let (None, Some(dir)) = (&found, dirs.pop()) {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if is_dir(&entry) {
                if first_visit(&mut visited, &path) {
                    dirs.push(path);
                }
            } else if entry.file_name().to_string_lossy() == file && plain_file(&entry).is_some() {
                found = Some(path);
            }
        }
    }
    let path = found.unwrap_or_else(|| at.to_path_buf());
    if fs::metadata(&path).is_ok_and(|meta| !meta.is_file()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    loop {
        let was = match fs::read_to_string(&path) {
            Ok(was) => Some(was),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let mut body = was.clone().unwrap_or_else(|| new_note_text(&name));
        let end = line_ending(&body);
        if !body.ends_with('\n') {
            body.push_str(end);
        }
        let text = text.trim();
        body.push_str(&if text.starts_with("- ") { format!("{text}{end}") } else { format!("- {text}{end}") });
        if write_over(&path, was.as_deref().map(str::as_bytes), body.as_bytes())? {
            return Ok(path);
        }
    }
}

pub fn save(
    dir: &Path,
    current: Option<&Path>,
    was: Option<&str>,
    synced: bool,
    content: &str,
) -> io::Result<Option<PathBuf>> {
    let title = title_of(content);
    let Some(path) = current else {
        loop {
            let target = create_free(dir, &title, "md")?.0;
            match write_over(&target, Some(b""), content.as_bytes()) {
                Ok(true) => return Ok(Some(target)),
                Ok(false) => continue,
                Err(e) => {
                    remove_if_empty(&target);
                    return Err(e);
                }
            }
        }
    };
    let target = title_rename(path, &title, synced).filter(|to| !taken_by_other(path, to));
    if let Some(target) = &target {
        platform::atomic::allowed(target)?;
    }
    if !write_over(path, was.map(str::as_bytes), content.as_bytes())? {
        return Ok(None);
    }
    match target {
        Some(target) if rename(path, &target).is_ok() => Ok(Some(target)),
        _ => Ok(Some(path.to_path_buf())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform::scratch::TempDir;

    #[test]
    fn capture_appends_a_line_to_the_note_of_the_day() {
        let root = TempDir::new("capture");
        fs::create_dir_all(root.join("Journal")).unwrap();
        fs::create_dir_all(root.join(".trash")).unwrap();
        let made = capture(&root, "2026-10-10", "call Zoë").unwrap();
        assert_eq!(made, root.join("2026-10-10.md"));
        assert_eq!(fs::read_to_string(&made).unwrap(), "# 2026-10-10\n\n- call Zoë\n");
        capture(&root, "2026-10-10", "- [ ] buy bread").unwrap();
        assert_eq!(fs::read_to_string(&made).unwrap(), "# 2026-10-10\n\n- call Zoë\n- [ ] buy bread\n");
        let filed = root.join("Journal/2026-10-11.md");
        fs::write(&filed, "# 2026-10-11\n\nno line ending").unwrap();
        fs::write(root.join(".trash/2026-10-11.md"), "thrown away").unwrap();
        assert_eq!(capture(&root, "2026-10-11", "an idea").unwrap(), filed);
        assert_eq!(fs::read_to_string(&filed).unwrap(), "# 2026-10-11\n\nno line ending\n- an idea\n");
        assert_eq!(fs::read_to_string(root.join(".trash/2026-10-11.md")).unwrap(), "thrown away");
    }

    #[test]
    fn a_name_is_taken_whatever_its_case() {
        let root = TempDir::new("taken");
        fs::create_dir_all(root.join("Folder")).unwrap();
        fs::write(root.join("Plan.md"), "# Plan\n\n").unwrap();
        assert_eq!(name_taken(&root, "plan.MD"), Some(root.join("Plan.md")));
        assert_eq!(name_taken(&root, "folder"), Some(root.join("Folder")));
        assert_eq!((name_taken(&root, "Other.md"), name_taken(&root.join("absent"), "x")), (None, None));
        fs::write(root.join("B.md"), "").unwrap();
        assert!(rename(&root.join("B.md"), &root.join("pLAN.md")).is_err());
        rename(&root.join("B.md"), &root.join("b.md")).unwrap();
        assert!(root.join("b.md").exists());
        let path = root.join("Plan.md");
        assert_eq!(title_rename(&path, "Other", true), Some(root.join("Other.md")));
        assert_eq!((title_rename(&path, "Other", false), title_rename(&path, "Plan", true)), (None, None));
        assert_eq!(new_note_text("Plan"), "# Plan\n\n");
    }

    #[test]
    fn free_names_are_numbered_and_reserved() {
        let root = TempDir::new("free");
        assert_eq!(free_path(&root, "Note", "md"), root.join("Note.md"));
        let (first, _) = create_free(&root, "Note", "md").unwrap();
        let (second, _) = create_free(&root, "note", "MD").unwrap();
        let (third, _) = create_free(&root, "Note", "md").unwrap();
        assert_eq!((first, second, third), (root.join("Note.md"), root.join("note 2.MD"), root.join("Note 3.md")));
        assert_eq!(free_path(&root, "Folder", ""), root.join("Folder"));
        fs::write(root.join("Café.md"), "# Café\n").unwrap();
        let made = save(&root, None, None, false, "# Café\nother").unwrap().unwrap();
        assert_eq!(made, root.join("Café 2.md"));
        refuse_writes(&root.join("Café 3.md"), true);
        assert!(save(&root, None, None, false, "# Café\nagain").is_err());
        refuse_writes(&root.join("Café 3.md"), false);
        assert!(!root.join("Café 3.md").exists());
    }

    #[test]
    fn derives_titles() {
        assert_eq!(title_of("\n# Groceries: monday\nmilk"), "Groceries monday");
        assert_eq!(title_of("  [[x]] / y  "), "x  y");
        assert_eq!(title_of("\n\n"), "Untitled");
        assert_eq!(title_of("# .."), "Untitled");
        assert_eq!(h1_of("\n# Groceries: monday\n"), Some("Groceries monday".into()));
        assert_eq!((h1_of("## Subtitle"), h1_of("text"), h1_of("# ")), (None, None, None));
    }

    #[test]
    fn a_save_over_another_program_s_writes_nothing() {
        let root = TempDir::new("save-over");
        let a = root.join("A.md");
        fs::write(&a, "# A\ntheirs\n").unwrap();
        for was in [Some("# A\n"), None] {
            assert_eq!(save(&root, Some(&a), was, true, "# B\nours\n").unwrap(), None);
        }
        assert!(rewrite(&a, "# A\n", "# A\nours\n").is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "# A\ntheirs\n");
        assert_eq!(save(&root, Some(&a), Some("# A\ntheirs\n"), true, "# A\nboth\n").unwrap(), Some(a.clone()));
        fs::remove_file(&a).unwrap();
        assert_eq!(save(&root, Some(&a), Some("# A\nboth\n"), true, "# A\nmore\n").unwrap(), None);
        assert_eq!(save(&root, Some(&a), None, true, "# A\nmore\n").unwrap(), Some(a.clone()));
        let names: Vec<_> = fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!((names, fs::read_to_string(&a).unwrap()), (vec!["A.md".into()], "# A\nmore\n".into()));
    }

    #[test]
    fn saves_and_renames() {
        let root = TempDir::new("test");
        let a = save(&root, None, None, true, "# A\n").unwrap().unwrap();
        assert_eq!(a, root.join("A.md"));
        assert_eq!(save(&root, None, None, true, "# A\n").unwrap().unwrap(), root.join("A 2.md"));
        let b = save(&root, Some(&a), Some("# A\n"), true, "# B\n").unwrap().unwrap();
        assert_eq!(b, root.join("B.md"));
        assert!(!a.exists());
        assert_eq!(save(&root, Some(&b), Some("# B\n"), true, "# A 2\n").unwrap().unwrap(), b);
        assert_eq!(save(&root, Some(&b), Some("# A 2\n"), false, "# Z\n").unwrap().unwrap(), b);
        assert_eq!(fs::read_to_string(&b).unwrap(), "# Z\n");
        assert_eq!(rescan(&root, &[]).0.len(), 2);
        let meta = "---\ntitle: other\n---\n";
        let c = save(&root, None, None, true, &format!("{meta}# Card\n---\n")).unwrap().unwrap();
        assert_eq!((c.clone(), h1_of(&format!("{meta}\n# Card\n"))), (root.join("Card.md"), Some("Card".into())));
        let c = rename_note(&c, "Map").unwrap();
        assert_eq!(fs::read_to_string(&c).unwrap(), format!("{meta}# Map\n---\n"));
        fs::remove_file(&c).unwrap();
        let before = fingerprint(&root);
        assert_eq!(before, fingerprint(&root));
        fs::write(root.join("elsewhere.md"), "x").unwrap();
        assert_ne!(before, fingerprint(&root));
        fs::remove_file(root.join("elsewhere.md")).unwrap();
        let drawing = root.join("café.svg");
        fs::write(&drawing, "<svg/>").unwrap();
        let before = fingerprint(&root);
        let later = fs::metadata(&drawing).unwrap().modified().unwrap() + std::time::Duration::from_secs(1);
        fs::File::options().write(true).open(&drawing).unwrap().set_modified(later).unwrap();
        assert_ne!(before, fingerprint(&root));
        fs::remove_file(&drawing).unwrap();
        let before = fingerprint(&root);
        fs::write(root.join("invoice.pdf"), "%PDF").unwrap();
        assert_ne!(before, fingerprint(&root));
        fs::remove_file(root.join("invoice.pdf")).unwrap();
        let (a, _) = staging(&root.join("Note.md")).unwrap();
        let (b, _) = staging(&root.join("Note.csv")).unwrap();
        let (c, _) = staging(&root.join("Note.md")).unwrap();
        assert!(a != b && a != c && b != c);
        for t in [a, b, c] {
            fs::remove_file(t).unwrap();
        }
        write(&root.join("Note.md"), "# Note\n").unwrap();
        assert!(!fs::read_dir(&root).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));
        fs::remove_file(root.join("Note.md")).unwrap();

        let c = rename_note(&root.join("A 2.md"), "C").unwrap();
        assert_eq!(fs::read_to_string(&c).unwrap(), "# A\n");
        fs::write(root.join("D.md"), "\n## D\ntext D\n").unwrap();
        let e = rename_note(&root.join("D.md"), "E").unwrap();
        assert_eq!(fs::read_to_string(&e).unwrap(), "\n## E\ntext D\n");
        fs::write(root.join("F.md"), "# F\n").unwrap();
        refuse_writes(&root.join("G.md"), true);
        assert!(rename_note(&root.join("F.md"), "G").is_err());
        refuse_writes(&root.join("G.md"), false);
        assert!(root.join("F.md").exists() && !root.join("G.md").exists());
        fs::remove_file(root.join("F.md")).unwrap();
        assert!(rename_note(&e, "C").is_err() && e.exists());

        fs::create_dir(root.join("empty")).unwrap();
        trash(&root, &c).unwrap();
        fs::write(&c, "other").unwrap();
        trash(&root, &c).unwrap();
        assert_eq!(fs::read_to_string(root.join(".trash/C.md")).unwrap(), "# A\n");
        assert_eq!(fs::read_to_string(root.join(".trash/C 2.md")).unwrap(), "other");
        fs::write(root.join("empty/Photo.PNG"), "").unwrap();
        let (notes, dirs, images) = rescan(&root, &[]);
        assert_eq!((notes.len(), dirs), (2, vec![root.join("empty")]));
        assert!(notes.iter().all(|n| n.text().is_some_and(|text| !text.is_empty())));
        assert_eq!(images, [root.join("empty/Photo.PNG")]);
        assert_eq!(clean_name(" ../a:b. "), Some("ab".into()));
        assert_eq!(clean_name(" . "), None);
    }

    #[test]
    fn keeps_icons_with_the_vault() {
        let root = TempDir::new("icons");
        fs::create_dir_all(root.join("Projects")).unwrap();
        assert!(load_icons(&root).unwrap().is_empty());
        let give = |path: &str, icon: &str| {
            change_icons(&root, |icons| icons.insert(root.join(path), icon.to_string()).is_none()).unwrap()
        };
        give("Projects", "rocket");
        let icons = give("Projects/Café.md", "idea");
        assert_eq!(icons.len(), 2);
        assert_eq!(fs::read_to_string(root.join(ICONS)).unwrap(), "idea\tProjects/Café.md\nrocket\tProjects\n");
        assert_eq!(load_icons(&root).unwrap(), icons);
        relocate_icons(&root, &root.join("Projects"), &root.join("Plans")).unwrap();
        assert_eq!(fs::read_to_string(root.join(ICONS)).unwrap(), "idea\tPlans/Café.md\nrocket\tPlans\n");
        fs::write(root.join(ICONS), b"star\tCaf\xe9.md\n").unwrap();
        assert!(change_icons(&root, |icons| icons.insert(root.join("A.md"), "star".into()).is_none()).is_err());
        assert_eq!(fs::read(root.join(ICONS)).unwrap(), b"star\tCaf\xe9.md\n");
    }

    #[test]
    fn concurrent_trash_and_restore_of_folders_never_share_a_name() {
        let root = TempDir::new("race");
        for i in 0..8 {
            fs::create_dir_all(root.join(format!("p{i}/Folder"))).unwrap();
            fs::write(root.join(format!("p{i}/Folder/n.md")), format!("note {i}")).unwrap();
        }
        let trashed: Vec<PathBuf> = (0..8)
            .map(|i| {
                let root = root.clone();
                std::thread::spawn(move || trash(&root, &root.join(format!("p{i}/Folder"))).unwrap())
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect();
        let mut contents: Vec<String> = trashed.iter().map(|p| fs::read_to_string(p.join("n.md")).unwrap()).collect();
        contents.sort();
        assert_eq!(
            contents,
            (0..8).map(|i| format!("note {i}")).collect::<Vec<_>>(),
            "no folder was merged into or replaced by another"
        );
        assert_eq!(trashed.iter().collect::<HashSet<_>>().len(), 8);
        let back: Vec<PathBuf> = trashed
            .into_iter()
            .map(|p| {
                let root = root.clone();
                std::thread::spawn(move || restore(&root, &p).unwrap())
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect();
        assert_eq!(back.iter().collect::<HashSet<_>>().len(), 8);
        assert!(back.iter().all(|p| p.join("n.md").is_file()));
        let before = fs::read_dir(&root).unwrap().count();
        assert!(restore(&root, &root.join("absent")).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), before);
    }

    #[test]
    fn ignores_reads_and_hidden_files() {
        use notify::{
            EventKind,
            event::{AccessKind, CreateKind},
        };
        let root = Path::new("/v");
        let event = |kind, path: &str| Event::new(kind).add_path(root.join(path));
        let created = EventKind::Create(CreateKind::File);
        assert!(matters(root, &event(created, "a.md")));
        assert!(matters(root, &event(created, "folder/a.md")));
        assert!(!matters(root, &event(created, ".trash/a.md")));

        assert!(!matters(root, &event(created, ".git/objects/ab")));
        assert!(!matters(root, &event(EventKind::Access(AccessKind::Read), "a.md")));
        assert!(matters(root, &Event::new(created).add_path("/elsewhere/.x".into())));
        assert!(matters(root, &Event::new(created)));
    }

    #[cfg(unix)]
    #[test]
    fn scan_survives_symlink_loops() {
        let root = TempDir::new("loop");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/Note.md"), "# Note\n").unwrap();
        std::os::unix::fs::symlink(&root, root.join("a/b/loop")).unwrap();
        std::os::unix::fs::symlink(root.join("a"), root.join("alias")).unwrap();
        let (notes, dirs, _) = rescan(&root, &[]);
        assert_eq!(notes.len(), 1, "{:?}", notes.iter().map(|n| &n.path).collect::<Vec<_>>());
        assert!(dirs.len() <= 3, "{dirs:?}");
        assert_eq!(fingerprint(&root), fingerprint(&root));
    }

    #[test]
    fn finds_the_templates_folder() {
        let root = Path::new("/v");
        let dirs: Vec<PathBuf> =
            ["/v/Notes", "/v/Modèles", "/v/Notes/Templates"].into_iter().map(PathBuf::from).collect();
        assert_eq!(template_dir(root, &dirs), Some(PathBuf::from("/v/Modèles")));
        for name in ["templates", "TEMPLATES", "Modeles", "MODÈLES", "modèles"] {
            assert_eq!(template_dir(root, &[root.join(name)]), Some(root.join(name)), "{name}");
        }
        assert_eq!(
            template_dir(root, &[PathBuf::from("/v/Notes/Templates"), root.join("Template"), root.join("Modèle")]),
            None
        );
        assert_eq!(template_dir(root, &[]), None);
        assert!(in_templates(root, Path::new("/v/Templates/Meeting.md")));
        assert!(in_templates(root, Path::new("/v/modèles/Projects/Plan.md")));
        assert!(!in_templates(root, Path::new("/v/Templates")));
        assert!(!in_templates(root, Path::new("/v/Notes/Templates/A.md")));
        assert!(!in_templates(root, Path::new("/v/Meeting.md")));
        assert!(!in_templates(root, Path::new("/other/Templates/A.md")));
    }

    #[test]
    fn imports_files_and_folders_without_overwriting() {
        let base = TempDir::new("import-a");
        let (vault, outside) = (base.join("vault"), base.join("outside"));
        fs::create_dir_all(&vault).unwrap();
        fs::create_dir_all(outside.join("Photos/café")).unwrap();
        fs::write(outside.join("Photos/a.png"), "a").unwrap();
        fs::write(outside.join("Photos/café/b.jpg"), "é").unwrap();
        fs::write(outside.join("Photos/.cache"), "hidden").unwrap();
        fs::write(outside.join("report.pdf"), "pdf").unwrap();
        fs::write(outside.join("empty.txt"), "").unwrap();
        fs::write(outside.join("no-extension"), "x").unwrap();
        fs::write(outside.join("a.tar.gz"), "z").unwrap();
        fs::create_dir(outside.join("Empty folder")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("report.pdf"), outside.join("Photos/link.pdf")).unwrap();
        let all: Vec<PathBuf> = ["report.pdf", "Photos", "empty.txt", "no-extension", "a.tar.gz", "Empty folder"]
            .iter()
            .map(|n| outside.join(n))
            .collect();
        let (done, problems) = import(&all, &vault);
        let names: Vec<_> = done.iter().map(|d| d.to.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["report.pdf", "Photos", "empty.txt", "no-extension", "a.tar.gz", "Empty folder"]);
        assert_eq!(
            done.iter().map(|d| (d.dir, d.files)).collect::<Vec<_>>(),
            [(false, 1), (true, 2), (false, 1), (false, 1), (false, 1), (true, 0)]
        );
        assert_eq!(fs::read_to_string(vault.join("Photos/café/b.jpg")).unwrap(), "é");
        assert!(!vault.join("Photos/.cache").exists() && !vault.join("Photos/link.pdf").exists());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(outside.join("Photos/a.png").is_file());
        fs::write(vault.join("report.pdf"), "mine").unwrap();
        let (again, _) = import(&all, &vault);
        let names: Vec<_> = again.iter().map(|d| d.to.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(
            names,
            ["report 2.pdf", "Photos 2", "empty 2.txt", "no-extension 2", "a.tar 2.gz", "Empty folder 2"]
        );
        assert_eq!(fs::read_to_string(vault.join("report.pdf")).unwrap(), "mine");
        let (third, _) = import(&[outside.join("report.pdf")], &vault);
        assert_eq!(third[0].to, vault.join("report 3.pdf"));
        assert!(
            fs::read_dir(&vault).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".stacks-part"))
        );
    }

    #[test]
    fn a_duplicate_takes_a_name_nobody_has() {
        let dir = TempDir::new("duplicate");
        fs::write(dir.join("Café.md"), "# Café").unwrap();
        fs::write(dir.join("café 2.md"), "another").unwrap();
        assert_eq!(duplicate(&dir.join("Café.md")).unwrap(), dir.join("Café 3.md"));
        assert_eq!(fs::read_to_string(dir.join("Café 3.md")).unwrap(), "# Café");
        assert_eq!(fs::read_to_string(dir.join("café 2.md")).unwrap(), "another");
        assert!(duplicate(&dir.join("absent.md")).is_err());
        assert_eq!(fs::read_dir(&*dir).unwrap().count(), 3);
    }

    #[test]
    fn imports_refuse_what_cannot_be_copied() {
        let base = TempDir::new("import-b");
        let vault = base.join("vault");
        fs::create_dir_all(vault.join("Sub")).unwrap();
        fs::write(base.join("f.md"), "# f").unwrap();
        let (done, problems) = import(
            &[base.join("vault"), vault.join("Sub"), base.join("absent.png"), base.join("f.md")],
            &vault.join("Sub"),
        );
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].to, vault.join("Sub/f.md"));
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].contains("itself") && problems[1].contains("itself"));
        let hidden = base.join(".cache");
        fs::write(&hidden, "x").unwrap();
        assert!(import(&[hidden], &vault).0.is_empty());
        let (none, problems) = import(&[base.join("f.md")], &base.join("no/where"));
        assert!(none.is_empty() && problems.len() == 1, "{problems:?}");
        assert_eq!(import(&[], &vault), (Vec::new(), Vec::new()));
        for name in ["a.PDF", "b.Mp4", "c.docx"] {
            assert!(is_attachment(Path::new(name)) && is_file_shown(Path::new(name)), "{name}");
        }
        for name in ["a.md", "b", "c.exe", ".pdf"] {
            assert!(!is_attachment(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn watcher_reports_a_new_note() {
        let root = TempDir::new("watch");
        let changed = Arc::new(Signal::default());
        let _watcher = watch(&root, changed.clone()).expect("the system must be able to watch a folder");
        fs::write(root.join("new.md"), "x").unwrap();
        let start = std::time::Instant::now();
        let mut seen = changed.take();
        while !seen && start.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(50));
            seen = changed.take();
        }
        assert!(seen, "no event in 10 s");
    }

    #[test]
    fn rescan_reuses_unchanged_notes() {
        let root = TempDir::new("reuse");
        fs::create_dir_all(root.join("Templates")).unwrap();
        let text = "---\naliases: [Nick]\n---\n#label [[Target]]\n";
        fs::write(root.join("A.md"), text).unwrap();
        fs::write(root.join("Templates/T.md"), text).unwrap();
        let (first, ..) = rescan_full(&root, &[]);
        let by = |notes: &[Note], name: &str| notes.iter().position(|n| n.name == name).unwrap();
        assert_eq!(first[by(&first, "A")].aliases[..], ["Nick".to_string()]);
        assert!(first[by(&first, "T")].aliases.is_empty());
        let (again, ..) = rescan_full(&root, &first);
        let (a, b) = (&first[by(&first, "A")], &again[by(&again, "A")]);
        assert!(
            Arc::ptr_eq(a.body.as_ref().unwrap(), b.body.as_ref().unwrap())
                && Arc::ptr_eq(&a.links, &b.links)
                && Arc::ptr_eq(&a.aliases, &b.aliases)
        );
        assert!(again[by(&again, "T")].tags.is_empty() && again[by(&again, "T")].aliases.is_empty());
        let known: Vec<Note> = first
            .iter()
            .cloned()
            .map(|mut n| {
                n.mtime = UNIX_EPOCH;
                n
            })
            .collect();
        let (reread, ..) = rescan_full(&root, &known);
        assert!(!Arc::ptr_eq(a.body.as_ref().unwrap(), reread[by(&reread, "A")].body.as_ref().unwrap()));
    }

    #[cfg(unix)]
    #[test]
    fn reports_unreadable_folders() {
        use std::os::unix::fs::PermissionsExt;
        let root = TempDir::new("unreadable");
        let deep = root.join("a/b/c/d");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(root.join("Café/Inside")).unwrap();
        fs::write(root.join("Note.md"), "# Note").unwrap();
        fs::write(deep.join("Deep.md"), "x").unwrap();
        fs::write(root.join("Café/Hidden.md"), "x").unwrap();
        let mode = |path: &Path, m: u32| fs::set_permissions(path, fs::Permissions::from_mode(m)).unwrap();
        mode(&root.join("Café/Inside"), 0o000);
        mode(&root.join("Café"), 0o000);
        if fs::read_dir(root.join("Café")).is_ok() {
            return eprintln!("permissions are not enforced here (root?): skipped");
        }
        mode(&deep, 0o311);
        let (notes, dirs, _, unreadable) = rescan_full(&root, &[]);
        let names: Vec<_> = notes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Note"]);
        assert!(
            dirs.contains(&root.join("Café")) && dirs.contains(&deep),
            "an unreadable folder is still a folder of the vault"
        );
        let mut got: Vec<_> =
            unreadable.iter().map(|(p, kind)| (p.strip_prefix(&root).unwrap().to_path_buf(), *kind)).collect();
        got.sort();
        assert_eq!(
            got,
            [
                (PathBuf::from("Café"), io::ErrorKind::PermissionDenied),
                (PathBuf::from("a/b/c/d"), io::ErrorKind::PermissionDenied)
            ]
        );
        mode(&root, 0o000);
        let (notes, _, _, unreadable) = rescan_full(&root, &[]);
        assert!(notes.is_empty() && unreadable == [(root.clone(), io::ErrorKind::PermissionDenied)]);
        for dir in [&root, &root.join("Café"), &root.join("Café/Inside"), &deep] {
            mode(dir, 0o755);
        }
        let (notes, _, _, unreadable) = rescan_full(&root, &[]);
        assert!(unreadable.is_empty() && notes.len() == 3, "{:?}", notes.iter().map(|n| &n.name).collect::<Vec<_>>());
        let empty = root.join("empty");
        fs::create_dir(&empty).unwrap();
        assert!(rescan_full(&empty, &[]).3.is_empty());
    }
}
