//! A note of the vault as the app keeps it in memory: name, path, tags, links and text.

use std::{path::PathBuf, sync::Arc, time::SystemTime};

use unicode_normalization::UnicodeNormalization;

use crate::markdown;

/// What a link names, in lowercase, its accents composed and without `.md`: the key under which a note answers, by
/// its name or by an alias. Always built by `NoteKey::of`, so two keys compare the way links match.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NoteKey(String);

impl NoteKey {
    pub fn of(name: &str) -> NoteKey {
        let name = md_stem(name.trim());
        NoteKey(if name.is_ascii() { name.to_ascii_lowercase() } else { name.to_lowercase().nfc().collect() })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The last part of a link that has folders, `c` in `a/b/c`; the whole key otherwise.
    pub fn name(&self) -> NoteKey {
        NoteKey(self.last().to_string())
    }

    fn last(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }

    /// A link written so may mean the file called `name`: by its whole text, or by its last part.
    pub fn may_mean(&self, name: &NoteKey) -> bool {
        self == name || self.last() == name.0
    }
}

/// `name` without its `.md`, in any case. `.md` alone is a name.
pub fn md_stem(name: &str) -> &str {
    match name.len().checked_sub(3).filter(|at| *at > 0).and_then(|at| Some((name.get(..at)?, name.get(at..)?))) {
        Some((stem, end)) if end.eq_ignore_ascii_case(".md") && !stem.ends_with('/') => stem,
        _ => name,
    }
}

/// Tags, links and aliases of a text.
type Indexed = (Arc<[String]>, Arc<[NoteKey]>, Arc<[String]>);

#[derive(Clone)]
pub struct Note {
    pub name: String,
    pub path: PathBuf,
    // Tags, links and aliases are shared: copying a note (vault reread, comparison)
    // does not copy its lists.
    pub tags: Arc<[String]>,
    /// What its links name: a wikilink as written, folders included; a Markdown link by its file.
    pub links: Arc<[NoteKey]>,
    /// Its other names (`aliases` key of the front matter), as written.
    pub aliases: Arc<[String]>,
    pub mtime: SystemTime,
    /// It was read and holds nothing but white space. False for a note that could not be read.
    pub blank: bool,
    /// Whole text of the note, when somebody needs all of them: the agent server, the health scan. The
    /// app's own list has none, the index answers for it. `None` is « not here », never « empty ».
    pub body: Option<Arc<str>>,
}

impl Note {
    /// Tags, links and aliases of a note's text. A template has none: what it writes
    /// between `{{ }}` or after `#` is not its own.
    pub fn index(text: &str, template: bool) -> Indexed {
        if template {
            return (Arc::from([]), Arc::from([]), Arc::from([]));
        }
        let (tags, links) = markdown::index(text);
        (tags.into(), links.iter().map(|l| NoteKey::of(l)).collect(), markdown::aliases(text).into())
    }

    /// A note read from its text: the one way to build everything derived from it.
    pub fn from_text(name: String, path: PathBuf, mtime: SystemTime, text: Arc<str>, template: bool) -> Note {
        let (tags, links, aliases) = Note::index(&text, template);
        Note { name, path, tags, links, aliases, mtime, blank: text.trim().is_empty(), body: Some(text) }
    }

    /// The same note without its text.
    pub fn light(self) -> Note {
        Note { body: None, ..self }
    }

    /// Its text, if it is here.
    pub fn text(&self) -> Option<&str> {
        self.body.as_deref()
    }

    /// Stores the note's new text with all that derives from it, and returns the old text.
    pub fn set_text(&mut self, text: Arc<str>, template: bool) -> Option<Arc<str>> {
        (self.tags, self.links, self.aliases) = Note::index(&text, template);
        self.blank = text.trim().is_empty();
        self.body.replace(text)
    }

    /// A link written `key` targets this note: by its name, by the end of its path, or by an alias.
    pub fn answers(&self, key: &NoteKey) -> bool {
        self.named(key) || self.aliases.iter().any(|alias| NoteKey::of(alias) == *key)
    }

    /// A link written `key` targets this note by its name or by the end of its path.
    pub fn named(&self, key: &NoteKey) -> bool {
        let name = NoteKey::of(&self.name);
        if *key == name || !key.may_mean(&name) {
            return *key == name;
        }
        let path = NoteKey::of(&self.path.to_string_lossy().replace('\\', "/"));
        // `./a`, `../a` and `/a` say where to start from; here only the names of the folders count.
        let end = key.0.trim_start_matches(['.', '/']);
        path.0.strip_suffix(end).is_some_and(|before| before.ends_with('/'))
    }

    /// Which of two notes a link means when both answer it: the one nearest the top, then the shortest path, then
    /// the order of the paths. The same at every launch.
    pub fn rank(&self) -> (usize, usize, &std::path::Path) {
        (self.path.components().count(), self.path.as_os_str().len(), &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "---\naliases: [Pseudo]\n---\n# A\n#étiquette [[Cible]]\n";

    fn note(text: &str, template: bool) -> Note {
        Note::from_text("A".into(), "/v/A.md".into(), SystemTime::UNIX_EPOCH, Arc::from(text), template)
    }

    #[test]
    fn from_text_derives_everything() {
        let n = note(TEXT, false);
        assert_eq!(
            (&n.tags[..], &n.links[..], &n.aliases[..]),
            (&["étiquette".to_string()][..], &[NoteKey::of("cible")][..], &["Pseudo".to_string()][..])
        );
        // A template keeps the text and nothing derived from it; empty text is fine.
        let t = note(TEXT, true);
        assert!(t.tags.is_empty() && t.links.is_empty() && t.aliases.is_empty() && t.text() == Some(TEXT));
        let e = note("", false);
        assert!(e.tags.is_empty() && e.links.is_empty() && e.aliases.is_empty());
    }

    #[test]
    fn set_text_leaves_nothing_stale() {
        let mut n = note(TEXT, false);
        let old = n.set_text(Arc::from("# A\nMOT\n"), false);
        assert_eq!(old.as_deref(), Some(TEXT));
        assert!(n.tags.is_empty() && n.links.is_empty() && n.aliases.is_empty());
        assert_eq!(n.text(), Some("# A\nMOT\n"));
        // The same note rewritten as a template drops its aliases, tags and links.
        n.set_text(Arc::from(TEXT), true);
        assert!(n.tags.is_empty() && n.links.is_empty() && n.aliases.is_empty());
        // And back: the same as a fresh read.
        n.set_text(Arc::from(TEXT), false);
        assert_eq!(n.aliases[..], ["Pseudo".to_string()]);
    }

    #[test]
    fn a_light_note_is_not_an_empty_one() {
        let light = note(TEXT, false).light();
        assert_eq!((light.text(), light.blank, light.tags.len()), (None, false, 1));
        assert!(note(" \n", false).light().blank);
    }
}
