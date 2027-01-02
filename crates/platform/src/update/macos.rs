use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use logic::lang::{colon, tr};
use rustix::fs::{CWD, RenameFlags, renameat_with};

use super::run;

const PART: &str = ".Stacks.app.part";
const STAGED: &str = ".Stacks.app.new";

pub fn room(app: &Path) -> Result<PathBuf, String> {
    let dir = app.parent().ok_or("no parent folder")?;
    let staged = dir.join(STAGED);
    let part = dir.join(PART);
    clear(&part).and_then(|()| clear(&staged)).and_then(|()| fs::create_dir(&part)).map_err(|e| {
        let what = tr("Stacks cannot write in", "Stacks ne peut pas écrire dans");
        colon(format!("{what} {}", dir.display()), e)
    })?;
    Ok(staged)
}

pub fn stage(image: &Path, dir: &Path, staged: &Path) -> Result<PathBuf, String> {
    let (mount, part) = (dir.join("image"), staged.with_file_name(PART));
    fs::create_dir(&mount).map_err(|e| e.to_string())?;
    run(Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-verify", "-mountpoint"])
        .arg(&mount)
        .arg(image))?;
    let copied = run(Command::new("ditto").arg(mount.join("Stacks.app")).arg(&part));
    let _ = run(Command::new("hdiutil").args(["detach", "-force"]).arg(&mount));
    copied?;
    fs::rename(&part, staged).map_err(|e| e.to_string())?;
    Ok(staged.to_path_buf())
}

pub fn install(staged: &Path, app: &Path, restart: bool) -> Result<(), String> {
    renameat_with(CWD, staged, CWD, app, RenameFlags::EXCHANGE).map_err(|e| e.to_string())?;
    discard(staged);
    if restart { relaunch(app) } else { Ok(()) }
}

pub fn discard(staged: &Path) {
    let _ = clear(staged);
    let _ = clear(&staged.with_file_name(PART));
}

fn clear(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn relaunch(app: &Path) -> Result<(), String> {
    Command::new("sh")
        .args(["-c", r#"while kill -0 "$0" 2>/dev/null; do sleep 0.2; done; exec open "$1""#])
        .arg(std::process::id().to_string())
        .arg(app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}
