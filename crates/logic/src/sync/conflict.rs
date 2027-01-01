//! What a conflict copy is called: `Note (conflict 2026-10-09 laptop).md`, beside `Note.md`. The one source of these
//! names, for sync and for git; `logic::health::conflict_of` reads them back.

use crate::path::VaultPath;

/// The longest name of a copy, in bytes: disks take 255, and a number may follow.
const LONGEST: usize = 245;

/// The most a device's name may take, in bytes: as long as the name of a computer on a network.
const DEVICE: usize = 64;

/// The most an extension may take. Longer than this, it is only text after a dot.
const EXTENSION: usize = 100;

/// Where the other version of a file goes, beside it: `day` is written `2026-10-09`, `device` may be empty.
pub fn name(path: &VaultPath, day: &str, device: &str) -> VaultPath {
    beside(path, &file_name(path.name(), day, device))
}

/// The same place under another number, when the name is taken: `Note (conflict 2026-10-09 laptop) 2.md`.
pub fn numbered(path: &VaultPath, n: u32) -> VaultPath {
    let (stem, extension) = split(path.name());
    let dot = if extension.is_some() { "." } else { "" };
    beside(path, &format!("{stem} {n}{dot}{}", extension.unwrap_or_default()))
}

/// `name` for the last part of a path alone, as a disk spells it. The end of a name too long for the disk is left out.
pub fn file_name(name: &str, day: &str, device: &str) -> String {
    let (stem, extension) = split(name);
    let mut mark = format!("conflict {}", clean(day, DEVICE));
    let mut device = clean(device, DEVICE);
    if extension.is_none() {
        // The dot of `mac.local` would start an extension, and hide the mark from who looks for it.
        device = device.replace('.', "-");
    }
    if !device.is_empty() {
        mark = format!("{mark} {device}");
    }
    let end = match extension {
        Some(extension) => format!(" ({mark}).{}", cut(extension, EXTENSION)),
        None => format!(" ({mark})"),
    };
    format!("{}{end}", cut(stem, LONGEST.saturating_sub(end.len())))
}

/// A name and its extension. A leading dot starts none.
fn split(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], Some(&name[dot + 1..])),
        _ => (name, None),
    }
}

/// The first `most` bytes at the most, and no space at the end. Nothing but spaces stays as it is: a name needs something.
fn cut(text: &str, most: usize) -> &str {
    let text = &text[..text.floor_char_boundary(most)];
    let cut = text.trim_end();
    if cut.is_empty() { text } else { cut }
}

/// Without what no file name may hold on some system, nor the parentheses that close the mark.
fn clean(text: &str, most: usize) -> String {
    let kept: String = text.chars().filter(|c| !c.is_control() && !"/\\:*?\"<>|()".contains(*c)).collect();
    cut(kept.trim(), most).to_string()
}

fn beside(path: &VaultPath, name: &str) -> VaultPath {
    let folder = path.parent();
    let whole = if folder.is_root() { name.to_string() } else { format!("{folder}/{name}") };
    // It is made of parts of a path and of cleaned text, so it is one. If not, `path` itself: a copy is only ever
    // written where nothing is.
    VaultPath::new(&whole).unwrap_or_else(|_| path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::conflict_of;

    const DAY: &str = "2026-10-09";

    fn path(s: &str) -> VaultPath {
        VaultPath::new(s).unwrap()
    }

    fn named(p: &str, device: &str) -> String {
        name(&path(p), DAY, device).as_str().to_string()
    }

    /// As vault health reads a name: by its `Path`.
    fn stem(p: &VaultPath) -> String {
        std::path::Path::new(p.as_str()).file_stem().unwrap().to_str().unwrap().to_string()
    }

    #[test]
    fn a_copy_is_named_after_its_file_the_day_and_the_device() {
        for (file, device, copy) in [
            ("dir/Note.md", "laptop", "dir/Note (conflict 2026-10-09 laptop).md"),
            ("Note.md", "", "Note (conflict 2026-10-09).md"),
            ("Note.md", "mac.local", "Note (conflict 2026-10-09 mac.local).md"),
            ("a/sans extension", "pc", "a/sans extension (conflict 2026-10-09 pc)"),
            ("a/sans extension", "mac.local", "a/sans extension (conflict 2026-10-09 mac-local)"),
            (".gitignore", "pc", ".gitignore (conflict 2026-10-09 pc)"),
            (".env.local", "pc", ".env (conflict 2026-10-09 pc).local"),
            ("a.tar.GZ", "pc", "a.tar (conflict 2026-10-09 pc).GZ"),
            ("a.b/Note", "pc", "a.b/Note (conflict 2026-10-09 pc)"),
            ("d/a:b.md", "pc", "d/a:b (conflict 2026-10-09 pc).md"),
            ("Été.md", "Téléphone de Zoé", "Été (conflict 2026-10-09 Téléphone de Zoé).md"),
        ] {
            assert_eq!(named(file, device), copy);
        }
    }

    #[test]
    fn a_device_cannot_break_the_name() {
        for (device, kept) in [
            ("a/b\\c:d*e?f\"g<h>i|j", " abcdefghij"),
            ("  Mac (2) \n", " Mac 2"),
            ("x (conflict y)", " x conflict y"),
            ("../..", " ...."),
            ("/?", ""),
        ] {
            assert_eq!(named("d/Note.md", device), format!("d/Note (conflict {DAY}{kept}).md"), "{device:?}");
        }
    }

    #[test]
    fn a_taken_name_is_numbered() {
        for (file, second) in [
            ("d/Note.md", "d/Note (conflict 2026-10-09 m.local) 2.md"),
            ("Note", "Note (conflict 2026-10-09 m-local) 2"),
            (".env", ".env (conflict 2026-10-09 m-local) 2"),
        ] {
            assert_eq!(numbered(&name(&path(file), DAY, "m.local"), 2).as_str(), second);
        }
    }

    #[test]
    fn vault_health_knows_every_copy_and_every_disk_can_hold_it() {
        let long = "\u{928}".repeat(84);
        let stems = ["Note", "Mon (projet)", ".hidden", "a.b", " ", "x (conflict y", &long, &"a".repeat(255), "v1. b"];
        let extensions = ["", ".md", ".", &format!(".{}", "e".repeat(250)), &format!(".{}", "é".repeat(120))];
        let devices = ["", "pc", "mac.local", "a) (conflict b", "(", &"d".repeat(300), &"é.".repeat(99), "\u{1f600}"];
        for start in stems {
            for extension in extensions {
                let file = path(&format!("dir/{start}{extension}"));
                for device in devices {
                    let copy = name(&file, DAY, device);
                    assert!(copy.name().len() <= LONGEST, "{copy}");
                    assert_eq!(copy.parent(), file.parent());
                    assert_ne!(copy, file);
                    for copy in [copy.clone(), numbered(&copy, 2), numbered(&copy, 999_999_999)] {
                        assert!(copy.name().len() <= 255, "{copy}");
                        let stem = stem(&copy);
                        let of = conflict_of(&stem).unwrap_or_else(|| panic!("{copy}"));
                        assert!(file.name().starts_with(of) && !of.is_empty(), "{copy}");
                    }
                }
            }
        }
    }

    /// A copy of a copy is one too.
    #[test]
    fn a_copy_can_be_copied() {
        let twice = name(&name(&path("Note.md"), DAY, "a"), "2026-10-10", "b");
        assert_eq!(twice.as_str(), "Note (conflict 2026-10-09 a) (conflict 2026-10-10 b).md");
        assert_eq!(conflict_of(&stem(&twice)), Some("Note (conflict 2026-10-09 a)"));
    }
}
