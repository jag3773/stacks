use std::{path::PathBuf, sync::Arc, time::SystemTime};

use unicode_normalization::UnicodeNormalization;

use crate::markdown;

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

    pub fn name(&self) -> NoteKey {
        NoteKey(self.last().to_string())
    }

    fn last(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }

    pub fn may_mean(&self, name: &NoteKey) -> bool {
        self == name || self.last() == name.0
    }
}

pub fn md_stem(name: &str) -> &str {
    match name.len().checked_sub(3).filter(|at| *at > 0).and_then(|at| Some((name.get(..at)?, name.get(at..)?))) {
        Some((stem, end)) if end.eq_ignore_ascii_case(".md") && !stem.ends_with('/') => stem,
        _ => name,
    }
}

type Indexed = (Arc<[String]>, Arc<[NoteKey]>, Arc<[String]>);

#[derive(Clone)]
pub struct Note {
    pub name: String,
    pub path: PathBuf,
    pub tags: Arc<[String]>,
    pub links: Arc<[NoteKey]>,
    pub aliases: Arc<[String]>,
    pub mtime: SystemTime,
    pub blank: bool,
    pub body: Option<Arc<str>>,
}

impl Note {
    pub fn index(text: &str, template: bool) -> Indexed {
        if template {
            return (Arc::from([]), Arc::from([]), Arc::from([]));
        }
        let (tags, links) = markdown::index(text);
        (tags.into(), links.iter().map(|l| NoteKey::of(l)).collect(), markdown::aliases(text).into())
    }

    pub fn from_text(name: String, path: PathBuf, mtime: SystemTime, text: Arc<str>, template: bool) -> Note {
        let (tags, links, aliases) = Note::index(&text, template);
        Note { name, path, tags, links, aliases, mtime, blank: text.trim().is_empty(), body: Some(text) }
    }

    pub fn light(self) -> Note {
        Note { body: None, ..self }
    }

    pub fn text(&self) -> Option<&str> {
        self.body.as_deref()
    }

    pub fn set_text(&mut self, text: Arc<str>, template: bool) -> Option<Arc<str>> {
        (self.tags, self.links, self.aliases) = Note::index(&text, template);
        self.blank = text.trim().is_empty();
        self.body.replace(text)
    }

    pub fn answers(&self, key: &NoteKey) -> bool {
        self.named(key) || self.aliases.iter().any(|alias| NoteKey::of(alias) == *key)
    }

    pub fn named(&self, key: &NoteKey) -> bool {
        let name = NoteKey::of(&self.name);
        if *key == name || !key.may_mean(&name) {
            return *key == name;
        }
        let path = NoteKey::of(&self.path.to_string_lossy().replace('\\', "/"));
        let end = key.0.trim_start_matches(['.', '/']);
        path.0.strip_suffix(end).is_some_and(|before| before.ends_with('/'))
    }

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
        n.set_text(Arc::from(TEXT), true);
        assert!(n.tags.is_empty() && n.links.is_empty() && n.aliases.is_empty());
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
