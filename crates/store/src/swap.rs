use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use logic::lang::tr;
use platform::atomic::{free_path, staged_by};
use sha2::{Digest, Sha256};

use crate::{
    fs::{exchange, rename_new, unsupported},
    stamp::Stamp,
};

pub fn replace_if(staged: &Path, real: &Path, expected: impl Fn(&Path) -> bool) -> io::Result<bool> {
    let Ok(known) = state(real) else { return Ok(false) };
    if !expected(real) {
        return Ok(false);
    }
    let own = state(staged)?;
    let held = staged.with_file_name(Held::name(staged, &own, &known, real));
    fs::rename(staged, &held)?;
    let failed = |e| {
        fs::remove_file(&held).ok();
        Err(e)
    };
    match exchange(&held, real) {
        Err(e) if unsupported(&e) => return fs::rename(&held, real).map(|()| true).or_else(failed),
        Err(e) => return failed(e),
        Ok(()) => {}
    }
    if expected(&held) {
        fs::remove_file(&held).ok();
        return Ok(true);
    }
    put_back(&held, real, &own).map(|()| false)
}

fn put_back(held: &Path, real: &Path, own: &Stamp) -> io::Result<()> {
    let mut placed = *own;
    let mut mixed = false;
    loop {
        let theirs = state(held)?;
        if exchange(held, real).is_err() {
            return give_back(held, real);
        }
        let out = state(held)?;
        if out == placed {
            return if mixed { give_back(held, real) } else { fs::remove_file(held) };
        }
        mixed |= placed == *own && out.inode == own.inode;
        placed = theirs;
    }
}

fn give_back(held: &Path, real: &Path) -> io::Result<()> {
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let mut to = real.to_path_buf();
    loop {
        match rename_new(held, &to) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let dir = real.parent().unwrap_or(Path::new(""));
                to = free_path(dir, &part(real.file_stem()), &part(real.extension()));
            }
            done => return done,
        }
    }
}

fn state(path: &Path) -> io::Result<Stamp> {
    path.symlink_metadata().map(|meta| Stamp::of(&meta))
}

fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn sum_of(state: &Stamp) -> String {
    sum(format!("{} {} {}", state.size, state.mtime_ns, state.inode).as_bytes())
}

pub(crate) struct Held {
    pub process: u32,
    ours: String,
    old: String,
    name: String,
}

impl Held {
    fn name(staged: &Path, own: &Stamp, old: &Stamp, real: &Path) -> String {
        let staged = staged.file_stem().unwrap_or_default().to_string_lossy();
        let name = real.file_name().unwrap_or_default().as_encoded_bytes();
        format!("{staged}-{}-{}-{}.tmp", sum_of(own), sum_of(old), sum(name))
    }

    pub fn read(file: &str) -> Option<Held> {
        let mut parts = file.strip_suffix(".tmp")?.rsplitn(4, '-');
        let mut next = || parts.next().filter(|part| part.len() == 16).map(String::from);
        let (name, old, ours) = (next()?, next()?, next()?);
        Some(Held { process: staged_by(&format!("{}.tmp", parts.next()?))?, ours, old, name })
    }

    pub fn settle(&self, path: &Path) -> io::Result<bool> {
        let state = sum_of(&state(path)?);
        if state == self.ours || state == self.old {
            return fs::remove_file(path).map(|()| true);
        }
        let dir = path.parent().unwrap_or(Path::new(""));
        let named = |name: &OsStr| sum(name.as_encoded_bytes()) == self.name;
        let real = fs::read_dir(dir)?.flatten().map(|entry| entry.file_name()).find(|name| named(name));
        give_back(path, &real.map_or_else(|| nameless(path), |name| dir.join(name))).map(|()| false)
    }
}

fn nameless(path: &Path) -> PathBuf {
    let pdf = fs::read(path).is_ok_and(|bytes| bytes.starts_with(b"%PDF"));
    let name = tr("Recovered file", "Fichier récupéré");
    path.with_file_name(format!("{name}.{}", if pdf { "pdf" } else { "md" }))
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests;
