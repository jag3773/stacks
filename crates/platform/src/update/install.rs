use std::{
    fs::{DirBuilder, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use logic::{lang::tr, release::Statement};
use sha2::{Digest, Sha256};

use super::{KEYS, Release, curl, trusted};
use crate::{config, lock};

pub(super) const SIGNED: &str = ".sig";

#[derive(Debug, PartialEq)]
pub struct Ready {
    version: String,
    staged: PathBuf,
    app: PathBuf,
}

impl Ready {
    #[cfg(any(test, feature = "testing"))]
    pub fn of(version: &str, staged: &Path, app: &Path) -> Self {
        Self { version: version.into(), staged: staged.into(), app: app.into() }
    }

    pub fn is(&self, release: &Release) -> bool {
        self.version == release.version
    }

    pub fn install(&self, restart: bool) -> Result<(), String> {
        system::install(&self.staged, &self.app, restart && !cfg!(any(test, feature = "testing")))
    }

    pub fn discard(self) {
        system::discard(&self.staged);
    }
}

pub fn prepare(release: &Release) -> Result<Ready, String> {
    if cfg!(any(test, feature = "testing")) {
        return Err("no installation in tests".into());
    }
    let url = release.asset.as_deref().ok_or("nothing to download")?;
    if !trusted(url) {
        return Err(tr("untrusted download address", "adresse de téléchargement non fiable").into());
    }
    let app = super::installed_app().ok_or("not an installed app")?;
    let _turn = lock::take(&config::cache_dir().join("update.lock")).map_err(|e| e.to_string())?.ok_or(tr(
        "another window of Stacks is already downloading it",
        "une autre fenêtre de Stacks la télécharge déjà",
    ))?;
    let staged = system::room(&app)?;
    let dir = private_dir().map_err(|e| e.to_string())?;
    let made = download(url, &release.version, KEYS, &dir).and_then(|file| system::stage(&file, &dir, &staged));
    let _ = std::fs::remove_dir_all(&dir);
    if made.is_err() {
        system::discard(&staged);
    }
    made.map(|staged| Ready { version: release.version.clone(), staged, app })
}

fn private_dir() -> io::Result<PathBuf> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    for n in 0..100 {
        let dir = std::env::temp_dir().join(format!("stacks-update-{}-{stamp:x}-{n}", std::process::id()));
        let builder = DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            let mut builder = builder;
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder
        };
        match builder.create(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            made => return made.map(|()| dir),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, tr("no free folder", "aucun dossier libre")))
}

fn download(url: &str, version: &str, keys: &str, dir: &Path) -> Result<PathBuf, String> {
    let name = url.rsplit('/').next().filter(|n| !n.is_empty()).ok_or("no file name")?;
    let (file, signed) = (dir.join(name), dir.join("signed"));
    let note = format!("{url}{SIGNED}");
    run(curl(&note)
        .args(["-fL", "--max-time", "60", "--max-filesize", "4096", "-A", "stacks", "-o"])
        .arg(&signed)
        .arg(&note))?;
    let statement = std::fs::read_to_string(&signed)
        .ok()
        .and_then(|text| Statement::read(&text, keys))
        .ok_or(tr("its signature is not the one of Stacks", "sa signature n'est pas celle de Stacks"))?;
    if statement.version != version || statement.file != name {
        return Err(tr("its signature is for another version", "sa signature est celle d'une autre version").into());
    }
    run(curl(url).args(["-fL", "--max-time", "900", "-A", "stacks", "-o"]).arg(&file).arg(url))?;
    verify(&file, &statement.sha256)?;
    Ok(file)
}

fn verify(file: &Path, expected: &str) -> Result<(), String> {
    let mut hasher = Sha256::new();
    io::copy(&mut File::open(file).map_err(|e| e.to_string())?, &mut hasher).map_err(|e| e.to_string())?;
    if format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(tr(
            "the download does not match its checksum",
            "le fichier téléchargé ne correspond pas à sa somme de contrôle",
        )
        .into())
    }
}

fn run(command: &mut Command) -> Result<(), String> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&out.stderr);
    Err(message.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("failed").trim().to_string())
}

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;

#[cfg(windows)]
#[path = "windows.rs"]
mod system;

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use std::path::{Path, PathBuf};

    const NO: &str = "not supported on this system";

    pub fn room(_: &Path) -> Result<PathBuf, String> {
        Err(NO.into())
    }

    pub fn stage(_: &Path, _: &Path, _: &Path) -> Result<PathBuf, String> {
        Err(NO.into())
    }

    pub fn install(_: &Path, _: &Path, _: bool) -> Result<(), String> {
        Err(NO.into())
    }

    pub fn discard(_: &Path) {}
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
