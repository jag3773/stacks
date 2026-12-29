//! What a link reaches. Every name of the vault is kept in memory, so a link is resolved without a question
//! to the database.

use std::collections::{HashMap, HashSet};

use logic::{markdown::WikiLink, path::VaultPath};
use platform::atomic::name_key;

/// A file a link can reach.
#[derive(Clone)]
pub(crate) struct Named {
    pub path: VaultPath,
    /// A template answers no link, except by its whole path.
    pub template: bool,
    pub aliases: Vec<String>,
}

/// The files by their names and aliases, each list from the shortest path to the longest.
pub(crate) struct Names {
    files: Vec<Named>,
    by_name: HashMap<String, Vec<usize>>,
    by_alias: HashMap<String, Vec<usize>>,
}

impl Names {
    pub fn new(mut files: Vec<Named>) -> Names {
        files.sort_by_cached_key(|f| {
            let path = f.path.as_str();
            (path.matches('/').count(), path.chars().count(), path.to_string())
        });
        let (mut by_name, mut by_alias) = (HashMap::<_, Vec<_>>::new(), HashMap::<_, Vec<_>>::new());
        for (at, file) in files.iter().enumerate() {
            by_name.entry(name_key(file.path.name())).or_default().push(at);
            for alias in file.aliases.iter().filter(|_| !file.template) {
                by_alias.entry(name_key(alias)).or_default().push(at);
            }
        }
        Names { files, by_name, by_alias }
    }

    /// The same files once `from`, a file or a folder, is called `to`.
    pub fn renamed(&self, from: &VaultPath, to: &VaultPath) -> Names {
        let renamed = |file: &Named| Named { path: moved(&file.path, from, to), ..file.clone() };
        Names::new(self.files.iter().map(renamed).collect())
    }

    /// The keys (`link_key`) of every link that can reach the file `at`, or one in it.
    pub fn keys_in(&self, at: &VaultPath) -> HashSet<String> {
        let files = self.files.iter().filter(|file| file.path.is_in(at));
        files.flat_map(|file| file.aliases.iter().map(String::as_str).chain([file.path.name()])).map(link_key).collect()
    }

    /// The same files without this one.
    pub fn without(&self, gone: &VaultPath) -> Names {
        Names::new(self.files.iter().filter(|file| file.path != *gone).cloned().collect())
    }

    /// The file that a wikilink reaches from the note `from`. `link` is what is between the brackets, or the
    /// whole link. Its name is read as `reach` does.
    pub fn resolve(&self, link: &str, from: &VaultPath) -> Option<VaultPath> {
        let link = link.trim().trim_start_matches('!');
        let inner = link.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")).unwrap_or(link);
        let parsed = WikiLink::parse(inner);
        if parsed.target().is_empty() {
            // `[[#Heading]]`: the note itself.
            return parsed.anchor().map(|_| from.clone());
        }
        self.reach(parsed.target(), from)
    }

    /// The file that a target reaches from the note `from`, whether a wikilink or a Markdown link names it. In
    /// order: the file at this very path, from the top of the vault, then from the folder of the note; one whose
    /// path ends so, the shortest first; an alias. The extension `.md` may be left out.
    pub fn reach(&self, target: &str, from: &VaultPath) -> Option<VaultPath> {
        let found = match place(target, from) {
            Some((path, exact)) => self.by_path(&path, exact, from),
            None => None,
        };
        let alias = || self.by_alias.get(&name_key(target)).and_then(|files| self.nearest(files.iter().copied(), from));
        found.or_else(alias).map(|at| self.files[at].path.clone())
    }

    /// `target`, read from the folder of `from` and from nowhere else, is this file.
    pub fn leads(&self, target: &str, from: &VaultPath, file: &VaultPath) -> bool {
        let here = if is_relative(target) { target.to_string() } else { format!("./{target}") };
        let found = place(&here, from).and_then(|(path, _)| self.at(&path));
        !target.starts_with('/') && found.is_some_and(|at| self.files[at].path == *file)
    }

    /// Every file with this name, whatever its case or accent encoding, the shortest path first.
    pub fn called(&self, name: &str) -> Vec<VaultPath> {
        let files = self.by_name.get(&name_key(name)).into_iter().flatten();
        files.map(|&at| self.files[at].path.clone()).collect()
    }

    /// The files called so, a note before another file, in the order of the paths.
    fn named(&self, path: &VaultPath) -> impl Iterator<Item = usize> + Clone {
        let key = name_key(path.name());
        let files = |key: &str| self.by_name.get(key).map(Vec::as_slice).unwrap_or_default().iter().copied();
        files(&format!("{key}.md")).chain(files(&key))
    }

    /// The file at this path. On a disk that tells case apart, the very spelling first.
    fn at(&self, path: &VaultPath) -> Option<usize> {
        let is = |file: &str| file == path.as_str() || file.strip_suffix(".md") == Some(path.as_str());
        let key = path.fold_key();
        let folded = |file: String| file == key || file.strip_suffix(".md") == Some(&key);
        let mut named = self.named(path);
        named
            .clone()
            .find(|&at| is(self.files[at].path.as_str()))
            .or_else(|| named.find(|&at| folded(self.files[at].path.fold_key())))
    }

    fn by_path(&self, path: &VaultPath, exact: bool, from: &VaultPath) -> Option<usize> {
        let whole = self.at(path);
        if whole.is_some() || exact {
            return whole;
        }
        // Of a plain name, `nearest` finds the file of the same folder, templates aside.
        let here = path.as_str().contains('/').then(|| from.parent().join(path.as_str()).ok()).flatten();
        let beside = here.and_then(|path| self.at(&path));
        let end = format!("/{}", path.fold_key());
        let ends_so = |at: &usize| {
            let file = self.files[*at].path.fold_key();
            file.ends_with(&end) || file.strip_suffix(".md").is_some_and(|file| file.ends_with(&end))
        };
        beside.or_else(|| self.nearest(self.named(path).filter(ends_so), from))
    }

    /// The one in the folder of `from`, or the first.
    fn nearest(&self, files: impl Iterator<Item = usize> + Clone, from: &VaultPath) -> Option<usize> {
        let folder = from.parent();
        let mut live = files.filter(|&at| !self.files[at].template);
        live.clone().find(|&at| self.files[at].path.parent() == folder).or_else(|| live.next())
    }
}

/// Where `path` is once `from` is called `to`.
pub(crate) fn moved(path: &VaultPath, from: &VaultPath, to: &VaultPath) -> VaultPath {
    if !path.is_in(from) {
        return path.clone();
    }
    to.join(path.as_str()[from.as_str().len()..].trim_start_matches('/')).unwrap_or_else(|_| path.clone())
}

/// The target says that it starts from the folder of the note.
pub(crate) fn is_relative(target: &str) -> bool {
    target.starts_with("./") || target.starts_with("../")
}

/// The path a target means, and whether it can be no other: `./` and `../` start from the folder of the note.
fn place(target: &str, from: &VaultPath) -> Option<(VaultPath, bool)> {
    if !is_relative(target) {
        return VaultPath::new(target.trim_start_matches('/')).ok().filter(|p| !p.is_root()).map(|p| (p, false));
    }
    let folder = from.parent();
    let mut parts: Vec<&str> = folder.as_str().split('/').filter(|part| !part.is_empty()).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()?),
            _ => parts.push(part),
        }
    }
    VaultPath::new(&parts.join("/")).ok().map(|p| (p, true))
}

/// The key under which a target is stored: its last part, folded, without `.md`. Whatever a link resolves
/// to, its key is that of the file's name or of one of its aliases.
pub(crate) fn link_key(target: &str) -> String {
    let last = target.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(target);
    let key = name_key(last.trim());
    match key.strip_suffix(".md") {
        Some(stem) if !stem.is_empty() => stem.to_string(),
        _ => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(s: &str) -> VaultPath {
        VaultPath::new(s).unwrap()
    }

    fn names(files: &[(&str, &[&str])]) -> Names {
        let named = |(p, aliases): &(&str, &[&str])| Named {
            path: path(p),
            template: p.starts_with("Templates/"),
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
        };
        Names::new(files.iter().map(named).collect())
    }

    #[test]
    fn a_link_follows_the_order_of_the_rules() {
        let names = names(&[
            ("Plan.md", &[]),
            ("d/Plan.md", &[]),
            ("e/a/Note.md", &[]),
            ("a/Note.md", &[]),
            ("b/deep/Note.md", &[]),
            ("c/x/Note.md", &["Plan", "Other name", "TCP/IP"]),
            ("c/x/photo.png", &[]),
            ("Templates/Meeting.md", &["Meet"]),
            ("v1.2 plan.md", &[]),
            ("Cafe\u{301}.md", &[]),
        ]);
        let to = |link: &str, from: &str| names.resolve(link, &path(from)).map(|p| p.as_str().to_string());
        let is = |link: &str, from: &str, want: &str| assert_eq!(to(link, from).as_deref(), Some(want), "{link}");
        // The very path, with or without its extension, whatever the case.
        is("a/Note", "z.md", "a/Note.md");
        is("a/note.md", "b/deep/z.md", "a/Note.md");
        is("Plan", "c/x/z.md", "Plan.md");
        // The end of a path.
        is("deep/Note", "a/z.md", "b/deep/Note.md");
        is("x/photo.png", "a/z.md", "c/x/photo.png");
        // The same folder, then the shortest path.
        is("Note", "b/deep/z.md", "b/deep/Note.md");
        is("Note.md", "c/x/z.md", "c/x/Note.md");
        is("Note", "z.md", "a/Note.md");
        is("Plan", "d/z.md", "Plan.md");
        // The same folder as the start of a path; the top of the vault comes before.
        is("x/Note.md", "c/z.md", "c/x/Note.md");
        is("a/Note", "e/z.md", "a/Note.md");
        // An alias comes last; with a slash too.
        is("other NAME", "z.md", "c/x/Note.md");
        is("TCP/IP", "z.md", "c/x/Note.md");
        // The rest of a link does not count.
        is("[[Note#Part|shown]]", "z.md", "a/Note.md");
        is("![[photo.png|300]]", "z.md", "c/x/photo.png");
        is("#Part", "a/Note.md", "a/Note.md");
        is("v1.2 plan", "z.md", "v1.2 plan.md");
        is("Caf\u{e9}", "z.md", "Caf\u{e9}.md");
        // Relative paths mean one place only.
        is("../a/Note.md", "b/z.md", "a/Note.md");
        is("./Note.md", "c/x/z.md", "c/x/Note.md");
        is("/a/Note", "z.md", "a/Note.md");
        for nowhere in ["./Note", "../../../Note", "z/Note", "Absent", "Meeting", "Meet", "", "https://x.org/a"] {
            assert_eq!(to(nowhere, "z.md"), None, "{nowhere}");
        }
        is("Templates/Meeting", "z.md", "Templates/Meeting.md");
    }

    #[test]
    fn the_key_of_a_link_is_the_key_of_what_it_reaches() {
        for (target, key) in
            [("a/Note.md", "note"), ("NOTE", "note"), ("x/Photo.PNG", "photo.png"), ("TCP/IP", "ip"), (".md", ".md")]
        {
            assert_eq!(link_key(target), key);
        }
    }
}
