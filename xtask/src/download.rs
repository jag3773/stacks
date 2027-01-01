//! Files of other projects, fetched from their releases: each is pinned by its SHA-256.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use sha2::{Digest, Sha256};

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// `<target>/<name>`: this program is `<target>/debug/xtask`, wherever the target folder is.
pub fn folder(name: &str) -> Result<PathBuf, String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let target = exe.ancestors().nth(2).ok_or("no target folder")?;
    Ok(target.join(name))
}

pub fn call(program: &str, args: &[&str], dir: &Path) -> Result<(), String> {
    let status = Command::new(program).args(args).current_dir(dir).status().map_err(|e| format!("{program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program}: {status}")) }
}

/// Downloads `url` as `name` in `dir` unless it is there already. A file with another sum is not kept.
pub fn fetch(url: &str, name: &str, sum: &str, dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(name);
    let is_right = || fs::read(&file).is_ok_and(|bytes| sha256(&bytes) == sum);
    if !is_right() {
        call(
            "curl",
            &["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--output", name, url],
            dir,
        )?;
        if !is_right() {
            let _ = fs::remove_file(&file);
            return Err(format!("{url} is not the file that was pinned (its SHA-256 differs): not used"));
        }
    }
    Ok(())
}
