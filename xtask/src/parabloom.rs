//! Fetches Parabloom, the program that comes with the app, where the tests look for it: `target/parabloom/`.

use std::env;
use std::path::Path;

use crate::download::{call, fetch as download, folder};

/// One release for everyone. Move it with the sums and `packaging/parabloom/licences.txt`.
const VERSION: &str = "0.3.0";
/// Its whole source, with that of MuPDF. The AGPL asks whoever gives the program to give this too.
const SOURCE: &str = "30236d9f2d8d171f0ceb62025eb155b264ac2da0e60532dd93dece5654cf004f";

/// The release for a machine, and its SHA-256.
fn target(os: &str, arch: &str) -> Option<(&'static str, &'static str)> {
    Some(match (os, arch) {
        ("linux", "x86_64") => {
            ("x86_64-unknown-linux-gnu", "1122a454ac3e7eec8cf5a8106705f07694386125b63dec4932cbdbeb37d5b026")
        }
        ("linux", "aarch64") => {
            ("aarch64-unknown-linux-gnu", "6abc7d2f6949df30e1d599f37d4d918f6ab0ce6fe64fbf6fb9516efb7a14ffd9")
        }
        ("macos", "aarch64") => {
            ("aarch64-apple-darwin", "82ec8245e50c788aa248177b9d9525b519419d11ef9afb517cf1495a7863c3fa")
        }
        ("macos", "x86_64") => {
            ("x86_64-apple-darwin", "01d050c63bef37fa2f5652cf9da0f72a0dc27364ef54eb6089066cb2afc0153a")
        }
        _ => return None,
    })
}

/// The name of an archive, and where it is.
fn archive(part: &str) -> (String, String) {
    let name = format!("parabloom-v{VERSION}-{part}.tar.gz");
    let url = format!("https://github.com/jag3773/parabloom/releases/download/v{VERSION}/{name}");
    (name, url)
}

/// Downloads the program unless it is there already, checks it, unpacks it, and says where it is.
pub fn fetch() -> Result<(), String> {
    let (target, sum) = target(env::consts::OS, env::consts::ARCH)
        .ok_or_else(|| format!("no Parabloom is pinned for {} {}", env::consts::OS, env::consts::ARCH))?;
    let (name, url) = archive(target);
    let dir = folder("parabloom")?;
    download(&url, &name, sum, &dir)?;
    let member = format!("parabloom-v{VERSION}-{target}/parabloom");
    call("tar", &["-xzf", &name, "--strip-components", "1", &member], &dir)?;
    println!("{}", dir.join("parabloom").display());
    Ok(())
}

/// Puts the archive of the source in `to`, for a release to offer beside the app.
pub fn source(to: &Path) -> Result<(), String> {
    let (name, url) = archive("source");
    download(&url, &name, SOURCE, to)
}

#[test]
fn the_licences_are_those_of_the_version_that_is_fetched() {
    let text = include_str!("../../packaging/parabloom/licences.txt");
    let (_, url) = archive("source");
    assert!(text.starts_with(&format!("Parabloom {VERSION}\n")) && text.contains(&url));
    assert!(text.contains("GNU AFFERO GENERAL PUBLIC LICENSE") && text.contains("MIT License"));
}
