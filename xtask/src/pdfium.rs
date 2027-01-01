//! Fetches PDFium, the library that reads PDFs, where the tests look for it: `target/pdfium/`.

use std::env;

use crate::download::{call, fetch as download, folder};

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

/// Downloads the archive unless it is there already, checks it, and unpacks the library beside it, with
/// its licences. Nothing is unpacked from an archive with another sum.
pub fn fetch() -> Result<(), String> {
    let (name, sum, library) = archive(env::consts::OS, env::consts::ARCH)
        .ok_or_else(|| format!("no PDFium is pinned for {} {}", env::consts::OS, env::consts::ARCH))?;
    let dir = folder("pdfium")?;
    let release = RELEASE.replace('/', "%2F");
    let url = format!("https://github.com/bblanchon/pdfium-binaries/releases/download/{release}/{name}");
    download(&url, name, sum, &dir)?;
    let member = format!("lib/{library}");
    call("tar", &["-xzf", name, "--strip-components", "1", &member], &dir)?;
    call("tar", &["-xzf", name, "LICENSE", "licenses"], &dir)?;
    println!("{}", dir.join(library).display());
    Ok(())
}
