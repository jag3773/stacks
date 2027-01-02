use logic::{
    markdown::{LinkStyle, Reference},
    path::VaultPath,
};

use crate::index::{Names, is_relative};

pub(super) struct Change<'a> {
    pub was: &'a VaultPath,
    pub note: &'a VaultPath,
    pub reached: &'a VaultPath,
    pub wanted: &'a VaultPath,
}

impl Change<'_> {
    pub fn target(&self, link: &Reference, names: &Names, after: &Names) -> Option<String> {
        let target = &*link.target;
        let reaches = |target: &str| after.reach(target, self.note).as_ref() == Some(self.wanted);
        let from_note = names.leads(target, self.was, self.reached)
            && (is_relative(target) || link.style == LinkStyle::Markdown && !self.was.parent().is_root());
        if reaches(target) && (!from_note || after.leads(target, self.note, self.wanted)) {
            return None;
        }
        let forms = if from_note { self.beside(target) } else { self.whole(target) };
        let long = forms.iter().filter(|_| self.wanted.is_note()).map(|form| format!("{form}.md"));
        let short = !target.to_lowercase().ends_with(".md");
        let all: Vec<String> = forms.iter().filter(|_| short || !self.wanted.is_note()).cloned().chain(long).collect();
        all.iter().find(|form| reaches(form)).or(all.last()).cloned()
    }

    fn wanted(&self) -> &str {
        let path = self.wanted.as_str();
        if self.wanted.is_note() { &path[..path.len() - ".md".len()] } else { path }
    }

    fn beside(&self, target: &str) -> Vec<String> {
        let path = relative(self.note.parent().as_str(), self.wanted());
        let marked = format!("./{path}");
        match path.starts_with("../") {
            true => vec![path],
            false if target.starts_with("./") => vec![marked],
            false => vec![path, marked],
        }
    }

    fn whole(&self, target: &str) -> Vec<String> {
        let path = self.wanted();
        let parts: Vec<&str> = path.split('/').collect();
        let written = target.trim_start_matches('/').split('/').count();
        let mut forms = Vec::new();
        let is = |file: &str| file.eq_ignore_ascii_case(target) || file.to_lowercase() == target.to_lowercase();
        let reached = self.reached.as_str();
        let had_all = target.contains('/') && (is(reached) || reached.strip_suffix(".md").is_some_and(is));
        if !target.starts_with('/') && !had_all && written < parts.len() {
            forms.push(parts[parts.len() - written..].join("/"));
        }
        forms.push(if target.starts_with('/') { format!("/{path}") } else { path.to_string() });
        forms
    }
}

fn relative(folder: &str, path: &str) -> String {
    let folder: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let path: Vec<&str> = path.split('/').collect();
    let same = folder.iter().zip(&path[..path.len() - 1]).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; folder.len() - same];
    parts.extend(&path[same..]);
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_between_two_places_is_the_shortest() {
        for (folder, path, way) in [
            ("", "a/b", "a/b"),
            ("a", "a/b", "b"),
            ("a/b", "c", "../../c"),
            ("a/b", "a/c/d", "../c/d"),
            ("a", "a", "../a"),
        ] {
            assert_eq!(relative(folder, path), way);
        }
    }
}
