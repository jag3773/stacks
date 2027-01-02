use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::config;

const DETACHED: u32 = 0x0000_0208;

pub fn room(_: &Path) -> Result<PathBuf, String> {
    let dir = config::cache_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let staged = dir.join("stacks-setup.exe");
    discard(&staged);
    Ok(staged)
}

pub fn stage(setup: &Path, _: &Path, staged: &Path) -> Result<PathBuf, String> {
    fs::copy(setup, staged).map_err(|e| e.to_string())?;
    Ok(staged.to_path_buf())
}

pub fn install(staged: &Path, _: &Path, restart: bool) -> Result<(), String> {
    Command::new(staged)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"])
        .arg(if restart { "/RELAUNCH=1" } else { "/RELAUNCH=0" })
        .creation_flags(DETACHED)
        .stdin(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

pub fn discard(staged: &Path) {
    let _ = fs::remove_file(staged);
}
