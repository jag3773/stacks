//! Puts in one folder the licences that go with a package of the app: ours, those of the fonts, of PDFium, of
//! Parabloom and of the files built into the app, and those of every crate in it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use serde_json::Value;

/// The files of this repository, under the name they get.
const OURS: [(&str, &str); 10] = [
    ("LICENSE", "Stacks.txt"),
    ("LICENSE-BREF", "Bref.txt"),
    ("NOTICE.md", "NOTICE.md"),
    ("packaging/parabloom/licences.txt", "Parabloom.txt"),
    ("crates/platform/fonts/OFL-Inter.txt", "Inter.txt"),
    ("crates/platform/fonts/OFL-JetBrainsMono.txt", "JetBrains Mono.txt"),
    ("crates/platform/fonts/OFL-SpaceGrotesk.txt", "Space Grotesk.txt"),
    ("crates/library/src/csl/citeproc/CPAL-1.0.txt", "citeproc-js, CPAL 1.0.txt"),
    ("crates/library/src/csl/citeproc/LICENSE", "citeproc-js.txt"),
    // Its own first lines name its authors and its licence, as those of the locale do.
    ("crates/library/src/csl/chicago-author-date.csl", "Chicago author-date style, CC BY-SA 3.0.csl"),
];

/// How the licence files of a crate begin, in capitals.
const NAMES: [&str; 6] = ["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"];

struct Part {
    name: String,
    licence: String,
    source: String,
    folder: PathBuf,
}

/// Writes the folder `to`, made if it is not there. `pdfium`: where `cargo xtask pdfium` unpacked it.
pub fn write(to: &Path, pdfium: &Path) -> Result<(), String> {
    let said = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no repository")?;
    let of_pdfium = to.join("PDFium");
    fs::create_dir_all(&of_pdfium).map_err(|e| said(&of_pdfium, e))?;
    let copy = |from: &Path, to: &Path| fs::copy(from, to).map(drop).map_err(|e| said(from, e));
    for (file, name) in OURS {
        copy(&root.join(file), &to.join(name))?;
    }
    copy(&root.join("crates/library/src/csl/locales-en-US.xml"), &to.join("US English locale, CC BY-SA 3.0.xml"))?;
    copy(&pdfium.join("LICENSE"), &of_pdfium.join("LICENSE"))?;
    let parts = pdfium.join("licenses");
    for entry in fs::read_dir(&parts).map_err(|e| said(&parts, e))?.flatten() {
        copy(&entry.path(), &of_pdfium.join(entry.file_name()))?;
    }
    let crates = crates(root)?;
    let file = to.join("Rust crates.txt");
    fs::write(&file, text(&crates)?).map_err(|e| said(&file, e))?;
    println!("the licences of {} crates in {}", crates.len(), to.display());
    Ok(())
}

fn cargo(root: &Path, args: &[&str]) -> Result<String, String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo).args(args).current_dir(root).output().map_err(|e| format!("cargo: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

/// The crates of others that are in the app built for this machine: neither those of the tests nor those that only
/// help to build it.
fn crates(root: &Path) -> Result<Vec<Part>, String> {
    let tree = cargo(root, &["tree", "--locked", "-p", "stacks", "-e", "normal", "--prefix", "none", "-f", "{p}"])?;
    // `name v1.2.3`, then what kind it is.
    let used: BTreeSet<(&str, &str)> = tree
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            words.next().zip(words.next()?.strip_prefix('v'))
        })
        .collect();
    let all: Value = serde_json::from_str(&cargo(root, &["metadata", "--locked", "--format-version", "1"])?)
        .map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for package in all["packages"].as_array().ok_or("no packages")?.iter().filter(|p| !p["source"].is_null()) {
        let said = |key: &str| package[key].as_str().unwrap_or_default().to_string();
        let (name, version) = (said("name"), said("version"));
        if used.contains(&(name.as_str(), version.as_str())) {
            let folder = PathBuf::from(said("manifest_path")).parent().ok_or("no folder")?.to_path_buf();
            let source = format!("https://crates.io/crates/{name}/{version}");
            found.push(Part { name: format!("{name} {version}"), licence: said("license"), source, folder });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// Each crate with its licence and its source, then each text once, under the crates that have it.
fn text(crates: &[Part]) -> Result<String, String> {
    let mut out =
        String::from("The crates built into Stacks, unmodified. The source of each is at the address given.\n\n");
    let mut texts: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for part in crates {
        let mut none = true;
        for file in fs::read_dir(&part.folder).map_err(|e| format!("{}: {e}", part.folder.display()))?.flatten() {
            let name = file.file_name().to_string_lossy().to_uppercase();
            if !NAMES.iter().any(|start| name.starts_with(start)) || !file.path().is_file() {
                continue;
            }
            if let Ok(text) = fs::read_to_string(file.path()) {
                none = false;
                texts.entry(text.trim().replace("\r\n", "\n")).or_default().push(&part.name);
            }
        }
        let missing = if none { " (it ships no text of its licence)" } else { "" };
        writeln!(out, "{}: {}{missing}, {}", part.name, part.licence, part.source).map_err(|e| e.to_string())?;
    }
    for (text, names) in texts {
        write!(out, "\n\n---- {}\n\n{text}\n", names.join(", ")).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_text_is_there_once_under_the_crates_that_have_it() {
        let root = env::temp_dir().join(format!("stacks-licences-{}", std::process::id()));
        let part = |name: &str, file: Option<&str>| {
            let folder = root.join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("README.md"), "not a licence").unwrap();
            file.into_iter().for_each(|text| fs::write(folder.join("License-MIT"), text).unwrap());
            Part { name: name.into(), licence: "MIT".into(), source: format!("https://x/{name}"), folder }
        };
        let said = text(&[part("a 1", Some("Same.\r\nText")), part("b 2", Some("Same.\nText\n")), part("c 3", None)]);
        fs::remove_dir_all(&root).unwrap();
        let said = said.unwrap();
        assert_eq!(said.matches("Same.\nText").count(), 1);
        assert!(said.contains("---- a 1, b 2\n") && !said.contains("not a licence"));
        assert!(said.contains("c 3: MIT (it ships no text of its licence), https://x/c 3\n"));
    }
}
