//! Fetches PDFium, the library that reads PDFs, where the tests look for it: `target/pdfium/`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use sha2::{Digest, Sha256};

/// One release for everyone. `crates/pdf` is built for its interface: move both together, with the sums.
const RELEASE: &str = "chromium/8179";

/// The archive of a machine, its SHA-256, and the file in it.
fn archive(os: &str, arch: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match (os, arch) {
        ("linux", "x86_64") => {
            ("pdfium-linux-x64.tgz", "b4766a6bf2856efbcc6c3cc7d6ae9022bdc6bb36ddc1acdd92d1f1873f773f4b", "libpdfium.so")
        }
        ("linux", "aarch64") => (
            "pdfium-linux-arm64.tgz",
            "18bb6d568257b28d14f6c3b8bfb48caf73d4615b319ca4d43b424c2a03431d9f",
            "libpdfium.so",
        ),
        ("macos", "aarch64") => (
            "pdfium-mac-arm64.tgz",
            "44b7c6f55dd33454d0909728bd0adf6c86a8e141b36f07a6b6f50e228e1dfb46",
            "libpdfium.dylib",
        ),
        ("macos", "x86_64") => (
            "pdfium-mac-x64.tgz",
            "b29bbfe37efcad5b443fa3556c0485ec96fc1992d5b19d84df49d48fbed1d0d2",
            "libpdfium.dylib",
        ),
        _ => return None,
    })
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// `<target>/pdfium`: this program is `<target>/debug/xtask`, wherever the target folder is.
pub fn folder() -> Result<PathBuf, String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let target = exe.ancestors().nth(2).ok_or("no target folder")?;
    Ok(target.join("pdfium"))
}

fn call(program: &str, args: &[&str], dir: &Path) -> Result<(), String> {
    let status = Command::new(program).args(args).current_dir(dir).status().map_err(|e| format!("{program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program}: {status}")) }
}

/// Downloads the archive unless it is there already, checks it, and unpacks the library beside it, with
/// its licences. Nothing is unpacked from an archive with another sum.
pub fn fetch() -> Result<(), String> {
    let (name, sum, library) = archive(env::consts::OS, env::consts::ARCH)
        .ok_or_else(|| format!("no PDFium is pinned for {} {}", env::consts::OS, env::consts::ARCH))?;
    let dir = folder()?;
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(name);
    let is_right = || fs::read(&file).is_ok_and(|bytes| sha256(&bytes) == sum);
    if !is_right() {
        let url = format!(
            "https://github.com/bblanchon/pdfium-binaries/releases/download/{}/{name}",
            RELEASE.replace('/', "%2F")
        );
        call(
            "curl",
            &["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--output", name, &url],
            &dir,
        )?;
        if !is_right() {
            let _ = fs::remove_file(&file);
            return Err(format!("{url} is not the file that was pinned (its SHA-256 differs): not used"));
        }
    }
    let member = format!("lib/{library}");
    call("tar", &["-xzf", name, "--strip-components", "1", &member], &dir)?;
    call("tar", &["-xzf", name, "LICENSE", "licenses"], &dir)?;
    println!("{}", dir.join(library).display());
    Ok(())
}
