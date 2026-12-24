//! Where a file is in a vault: a relative path with `/` between its parts, whatever the system.

use std::fmt;

use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::lang::fold;

/// A path inside a vault, relative to its root. It is a key: `/` separators and NFC accents, so the
/// same file has the same path on every system. The name as the disk spells it may differ in accent
/// encoding; `store` keeps that spelling and opens the file by it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VaultPath(String);

/// Why a text is not a path inside a vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathError {
    /// It starts at the root of the disk, or names a drive.
    Absolute,
    /// It leaves the vault through `..`.
    Outside,
    /// A part holds a character no file name may hold.
    Character(char),
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathError::Absolute => write!(f, "the path starts outside the vault"),
            PathError::Outside => write!(f, "the path leaves the vault"),
            PathError::Character(c) => write!(f, "a file name cannot hold {c:?}"),
        }
    }
}

impl std::error::Error for PathError {}

impl VaultPath {
    /// The path written `s`. Empty parts and `.` are dropped, `\` separates like `/`; the empty path
    /// is the vault's own folder.
    pub fn new(s: &str) -> Result<VaultPath, PathError> {
        if s.starts_with(['/', '\\']) || s.as_bytes().get(1) == Some(&b':') && s.as_bytes()[0].is_ascii_alphabetic() {
            return Err(PathError::Absolute);
        }
        let mut parts: Vec<&str> = Vec::new();
        for part in s.split(['/', '\\']) {
            match part {
                "" | "." => {}
                ".." => return Err(PathError::Outside),
                _ => match part.chars().find(|c| c.is_control()) {
                    Some(c) => return Err(PathError::Character(c)),
                    None => parts.push(part),
                },
            }
        }
        let joined = parts.join("/");
        Ok(VaultPath(if is_nfc(&joined) { joined } else { joined.nfc().collect() }))
    }

    /// The vault's own folder.
    pub fn root() -> VaultPath {
        VaultPath::default()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// The last part: `c.md` in `a/b/c.md`.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }

    /// The name without its extension: `c` in `a/b/c.md`. A leading dot starts no extension.
    pub fn stem(&self) -> &str {
        match self.name().rfind('.') {
            Some(dot) if dot > 0 => &self.name()[..dot],
            _ => self.name(),
        }
    }

    /// The extension in lowercase, without its dot; empty if there is none.
    pub fn extension(&self) -> String {
        match self.name().rfind('.') {
            Some(dot) if dot > 0 => self.name()[dot + 1..].to_lowercase(),
            _ => String::new(),
        }
    }

    /// The folder it is in; the root for a file at the root, and for the root itself.
    pub fn parent(&self) -> VaultPath {
        VaultPath(self.0.rsplit_once('/').map(|(dir, _)| dir.to_string()).unwrap_or_default())
    }

    /// `name` inside this folder. `name` may hold several parts.
    pub fn join(&self, name: &str) -> Result<VaultPath, PathError> {
        let inside = VaultPath::new(name)?;
        Ok(match (self.is_root(), inside.is_root()) {
            (true, _) => inside,
            (_, true) => self.clone(),
            _ => VaultPath(format!("{}/{}", self.0, inside.0)),
        })
    }

    /// It is `folder`, or in it, however deep.
    pub fn is_in(&self, folder: &VaultPath) -> bool {
        folder.is_root() || self.0.strip_prefix(&folder.0).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// The same path for a disk that ignores case and accent encoding: two paths with equal keys may
    /// be one file.
    pub fn fold_key(&self) -> String {
        self.0.to_lowercase().nfc().collect()
    }

    pub fn is_note(&self) -> bool {
        self.extension() == "md"
    }

    /// A part starts with a dot: the settings of an app, a trash folder.
    pub fn is_hidden(&self) -> bool {
        self.0.split('/').any(|part| part.starts_with('.'))
    }

    /// The path without case or accents, for a search typed by hand.
    pub fn search_key(&self) -> String {
        fold(&self.0)
    }
}

impl fmt::Display for VaultPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(s: &str) -> VaultPath {
        VaultPath::new(s).unwrap()
    }

    #[test]
    fn a_path_has_one_spelling() {
        assert_eq!(path("a//b/./c.md").as_str(), "a/b/c.md");
        assert_eq!(path("a\\b.md").as_str(), "a/b.md");
        assert_eq!(path("Cafe\u{301}.md"), path("Caf\u{e9}.md"));
        assert!(path("").is_root() && path("./").is_root());
    }

    #[test]
    fn a_path_stays_in_the_vault() {
        assert_eq!(VaultPath::new("/etc/passwd"), Err(PathError::Absolute));
        assert_eq!(VaultPath::new("C:\\x"), Err(PathError::Absolute));
        assert_eq!(VaultPath::new("a/../../b"), Err(PathError::Outside));
        assert_eq!(VaultPath::new("a\nb"), Err(PathError::Character('\n')));
        assert_eq!(path("a").join("../b"), Err(PathError::Outside));
    }

    #[test]
    fn parts_of_a_path() {
        let p = path("Refs/Caf\u{e9}.Notes.MD");
        assert_eq!((p.name(), p.stem(), p.extension().as_str()), ("Caf\u{e9}.Notes.MD", "Caf\u{e9}.Notes", "md"));
        assert_eq!((p.parent().as_str(), p.parent().parent().as_str()), ("Refs", ""));
        assert_eq!((path(".gitignore").stem(), path(".gitignore").extension().as_str()), (".gitignore", ""));
        assert_eq!(path("Refs").join("a/b.md").unwrap().as_str(), "Refs/a/b.md");
        assert_eq!(VaultPath::root().join("b.md").unwrap().as_str(), "b.md");
        assert!(p.is_in(&path("Refs")) && p.is_in(&VaultPath::root()) && !path("Refs2/a.md").is_in(&path("Refs")));
        assert!(path("a/.trash/b.md").is_hidden() && !p.is_hidden());
        assert_eq!(p.fold_key(), path("REFS/CAFE\u{301}.notes.md").fold_key());
    }
}
