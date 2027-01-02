use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use super::front;
use super::markdown::{self, Link, LinkStyle, Reference, WikiLink};
use super::note::{Note, NoteKey, md_stem};
use crate::lang::fold;

pub const HEAVY: u64 = 5 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Picture,
    Attachment,
    Document,
}

#[derive(Clone, Debug)]
pub struct File {
    pub path: PathBuf,
    pub bytes: u64,
    pub kind: FileKind,
}

pub struct Vault<'a> {
    pub notes: &'a [Note],
    pub files: &'a [File],
    pub dirs: &'a [PathBuf],
    pub template: &'a dyn Fn(&Note) -> bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    BrokenLink,
    TemplateLink,
    SameName,
    Conflict,
    BadFrontMatter,
    Empty,
    Unused,
    Heavy,
    Orphan,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Finding {
    BrokenLink { note: PathBuf, row: usize, target: String, closest: Vec<String> },
    TemplateLink { note: PathBuf, row: usize, target: String, template: PathBuf },
    SameName { name: String, notes: Vec<PathBuf> },
    Conflict { copy: PathBuf, original: Option<PathBuf> },
    BadFrontMatter { note: PathBuf, row: usize },
    Empty { note: PathBuf },
    Unused { path: PathBuf },
    Heavy { path: PathBuf, bytes: u64 },
    Orphan { note: PathBuf },
}

impl Finding {
    pub fn kind(&self) -> Kind {
        match self {
            Finding::BrokenLink { .. } => Kind::BrokenLink,
            Finding::TemplateLink { .. } => Kind::TemplateLink,
            Finding::SameName { .. } => Kind::SameName,
            Finding::Conflict { .. } => Kind::Conflict,
            Finding::BadFrontMatter { .. } => Kind::BadFrontMatter,
            Finding::Empty { .. } => Kind::Empty,
            Finding::Unused { .. } => Kind::Unused,
            Finding::Heavy { .. } => Kind::Heavy,
            Finding::Orphan { .. } => Kind::Orphan,
        }
    }

    pub fn safe_relink(&self) -> Option<(&Path, &str, &str)> {
        match self {
            Finding::BrokenLink { note, target, closest, .. } if closest.len() == 1 => {
                Some((note.as_path(), target.as_str(), closest[0].as_str()))
            }
            _ => None,
        }
    }
}

pub fn scan(vault: &Vault) -> Vec<Finding> {
    let live: Vec<&Note> = vault.notes.iter().filter(|n| !(vault.template)(n)).collect();
    let mut found = Vec::new();
    found.extend(links(vault, &live));
    found.extend(same_names(&live));
    found.extend(conflicts(vault));
    for (note, text) in live.iter().filter_map(|note| Some((note, note.text()?))) {
        if let Some(row) = bad_front_matter(text) {
            found.push(Finding::BadFrontMatter { note: note.path.clone(), row });
        }
        if is_empty(text) {
            found.push(Finding::Empty { note: note.path.clone() });
        }
    }
    found.extend(files(vault, &live));
    found.extend(orphans(vault, &live));
    found.sort_by(|a, b| a.kind().cmp(&b.kind()).then_with(|| place(a).cmp(&place(b))));
    found
}

pub fn broken_count(vault: &Vault) -> usize {
    let known = known_names(vault);
    let templates: HashSet<String> = vault.notes.iter().filter(|n| (vault.template)(n)).map(|n| key(&n.name)).collect();
    let live = vault.notes.iter().filter(|n| !(vault.template)(n));
    live.flat_map(|n| n.links.iter())
        .map(|link| (link, link.name()))
        .filter(|(link, name)| {
            ![link.as_str(), name.as_str()].iter().any(|key| known.contains(*key) || templates.contains(*key))
        })
        .count()
}

fn known_names(vault: &Vault) -> HashSet<String> {
    let mut known: HashSet<String> = HashSet::new();
    for note in vault.notes.iter().filter(|n| !(vault.template)(n)) {
        known.insert(key(&note.name));
        known.extend(note.aliases.iter().map(|alias| key(alias)));
    }
    known.extend(vault.files.iter().map(|file| file_key(&file.path)));
    known.extend(vault.dirs.iter().map(|dir| file_key(dir)));
    known
}

pub fn counts(found: &[Finding]) -> Vec<(Kind, usize)> {
    let mut counts: Vec<(Kind, usize)> = Vec::new();
    for finding in found {
        match counts.last_mut() {
            Some((kind, n)) if *kind == finding.kind() => *n += 1,
            _ => counts.push((finding.kind(), 1)),
        }
    }
    counts
}

pub fn safe_relinks(found: &[Finding]) -> Vec<(PathBuf, Vec<(String, String)>)> {
    let mut by_note: Vec<(PathBuf, Vec<(String, String)>)> = Vec::new();
    for (note, old, new) in found.iter().filter_map(Finding::safe_relink) {
        let pair = (old.to_string(), new.to_string());
        match by_note.iter_mut().find(|(path, _)| path == note) {
            Some((_, pairs)) if pairs.contains(&pair) => {}
            Some((_, pairs)) => pairs.push(pair),
            None => by_note.push((note.to_path_buf(), vec![pair])),
        }
    }
    by_note
}

pub fn apply_relinks(text: &str, pairs: &[(String, String)]) -> Option<String> {
    let mut out: Option<String> = None;
    for (old, new) in pairs {
        if let Some(changed) = markdown::relink(out.as_deref().unwrap_or(text), old, new) {
            out = Some(changed);
        }
    }
    out
}

pub fn unbracket(text: &str, row: usize, target: &str) -> Option<String> {
    let wanted = target.to_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        if i != row {
            out.push_str(line);
            continue;
        }
        let mut done = 0;
        for (range, link) in markdown::links(line) {
            let embed = range.start > 0 && line.as_bytes()[range.start - 1] == b'!';
            let shown = match link {
                Link::Wiki(name) if name.to_lowercase() == wanted => {
                    let link = WikiLink::parse(&line[range.start + 2..range.end - 2]);
                    link.alias.unwrap_or(link.to)
                }
                Link::File(path) if file_stem(&path).to_lowercase() == wanted => {
                    markdown::web_link(&line[range.clone()])
                        .map_or("", |(text, _)| &line[range.start + text.start..range.start + text.end])
                }
                _ => continue,
            };
            if embed {
                continue;
            }
            out.push_str(&line[done..range.start]);
            out.push_str(shown.trim());
            done = range.end;
            changed = true;
        }
        out.push_str(&line[done..]);
    }
    changed.then_some(out)
}

fn file_stem(path: &str) -> &str {
    let path = path.split('#').next().unwrap_or_default();
    md_stem(path.rsplit('/').next().unwrap_or_default())
}

pub fn closest<'a>(target: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let wanted = fold(target);
    let size = wanted.chars().count();
    let limit = (size / 4).clamp(1, 3);
    let mut best = limit + 1;
    let mut found: Vec<String> = Vec::new();
    for name in names {
        let folded = fold(name);
        if folded.chars().count().abs_diff(size) > limit {
            continue;
        }
        let distance = edits(&wanted, &folded);
        if distance > limit {
            continue;
        }
        if distance < best {
            best = distance;
            found.clear();
        }
        if distance == best && !found.iter().any(|known| known.to_lowercase() == name.to_lowercase()) {
            found.push(name.to_string());
        }
    }
    found
}

fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1).min(row[j] + 1).min(diagonal + usize::from(ca != *cb));
            diagonal = above;
        }
    }
    row[b.len()]
}

fn place(finding: &Finding) -> (&Path, usize) {
    match finding {
        Finding::BrokenLink { note, row, .. }
        | Finding::TemplateLink { note, row, .. }
        | Finding::BadFrontMatter { note, row } => (note.as_path(), *row),
        Finding::SameName { notes, .. } => (notes.first().map_or(Path::new(""), PathBuf::as_path), 0),
        Finding::Conflict { copy: path, .. }
        | Finding::Empty { note: path }
        | Finding::Unused { path }
        | Finding::Heavy { path, .. }
        | Finding::Orphan { note: path } => (path.as_path(), 0),
    }
}

fn file_key(path: &Path) -> String {
    key(&path.file_name().unwrap_or_default().to_string_lossy())
}

fn key(name: &str) -> String {
    NoteKey::of(name).as_str().to_string()
}

fn is_known(known: &HashSet<String>, link: &NoteKey) -> bool {
    known.contains(link.as_str()) || known.contains(link.name().as_str())
}

fn links(vault: &Vault, live: &[&Note]) -> Vec<Finding> {
    let known = known_names(vault);
    let templates: HashMap<String, &Note> =
        vault.notes.iter().filter(|n| (vault.template)(n)).map(|n| (key(&n.name), n)).collect();
    let names: Vec<&str> = live
        .iter()
        .map(|n| n.name.as_str())
        .chain(live.iter().flat_map(|n| n.aliases.iter().map(String::as_str)))
        .collect();
    let mut found = Vec::new();
    for note in live {
        if note.links.iter().all(|link| is_known(&known, link)) {
            continue;
        }
        let text = note.text().unwrap_or_default();
        let (mut row, mut at) = (0, 0);
        let mut seen: Vec<(usize, NoteKey)> = Vec::new();
        for link in markdown::read(text).references.iter().filter(|link| !link.property) {
            row += text[at..link.range.start].matches('\n').count();
            at = link.range.start;
            let target = link_name(link);
            let name = NoteKey::of(target);
            if target.is_empty() || is_known(&known, &name) || seen.contains(&(row, name.clone())) {
                continue;
            }
            let (note, target) = (note.path.clone(), target.to_string());
            found.push(match templates.get(name.name().as_str()) {
                Some(template) => Finding::TemplateLink { note, row, target, template: template.path.clone() },
                None => {
                    let closest = closest(&target, names.iter().copied());
                    Finding::BrokenLink { note, row, target, closest }
                }
            });
            seen.push((row, name));
        }
    }
    found
}

fn link_name<'a>(link: &'a Reference) -> &'a str {
    match link.style {
        LinkStyle::Wiki => &link.target,
        LinkStyle::Markdown => md_stem(link.target.rsplit('/').next().unwrap_or_default()),
    }
}

fn same_names(live: &[&Note]) -> Vec<Finding> {
    let mut by_name: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for note in live {
        let keys =
            std::iter::once(note.name.to_lowercase()).chain(note.aliases.iter().map(|alias| alias.to_lowercase()));
        for key in keys {
            let paths = by_name.entry(key).or_default();
            if !paths.contains(&note.path) {
                paths.push(note.path.clone());
            }
        }
    }
    let mut found: Vec<Finding> = by_name
        .into_iter()
        .filter(|(_, notes)| notes.len() > 1)
        .map(|(name, mut notes)| {
            notes.sort();
            Finding::SameName { name, notes }
        })
        .collect();
    found.sort_by(|a, b| place(a).cmp(&place(b)));
    found
}

pub fn conflict_of(stem: &str) -> Option<&str> {
    let open = stem.rfind(" (conflict ")?;
    let rest = &stem[open + " (conflict ".len()..];
    let close = rest.find(')')?;
    let date = rest[..close].split(' ').next()?;
    let is_date = date.len() == 10
        && date.char_indices().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
    let tail = &rest[close + 1..];
    let numbered = tail.is_empty()
        || tail.strip_prefix(' ').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    (open > 0 && is_date && numbered).then(|| &stem[..open])
}

fn conflicts(vault: &Vault) -> Vec<Finding> {
    let paths: Vec<&Path> = vault
        .notes
        .iter()
        .filter(|n| !(vault.template)(n))
        .map(|n| n.path.as_path())
        .chain(vault.files.iter().map(|f| f.path.as_path()))
        .collect();
    let present: HashSet<&Path> = paths.iter().copied().collect();
    paths
        .iter()
        .filter_map(|path| {
            let stem = path.file_stem()?.to_string_lossy();
            let base = conflict_of(&stem)?;
            let name = match path.extension() {
                Some(extension) => format!("{base}.{}", extension.to_string_lossy()),
                None => base.to_string(),
            };
            let original = path.with_file_name(name);
            let original = present.contains(original.as_path()).then_some(original);
            Some(Finding::Conflict { copy: path.to_path_buf(), original })
        })
        .collect()
}

pub fn bad_front_matter(text: &str) -> Option<usize> {
    if !text.split_inclusive('\n').next().is_some_and(|first| first.trim_end() == "---") {
        return None;
    }
    let end = markdown::front_matter(text);
    if end == 0 {
        return Some(0);
    }
    let lines: Vec<&str> = text[..end].lines().collect();
    let inner = &lines[1..lines.len().saturating_sub(1)];
    inner
        .iter()
        .position(|line| {
            let trimmed = line.trim();
            let read = trimmed.is_empty()
                || trimmed.starts_with('#')
                || line.starts_with([' ', '\t'])
                || trimmed.starts_with("- ")
                || trimmed == "-"
                || line
                    .split_once(':')
                    .is_some_and(|(key, _)| !key.trim().is_empty() && !key.contains(['[', '{', '"']));
            !read
        })
        .map(|i| i + 1)
}

const PLAIN: [&str; 13] = [
    "title",
    "titre",
    "alias",
    "aliases",
    "tag",
    "tags",
    "date",
    "created",
    "modified",
    "updated",
    "cssclass",
    "cssclasses",
    "publish",
];

fn properties_say_something(text: &str) -> bool {
    let plain = |key: &str| PLAIN.contains(&key.to_lowercase().as_str());
    front::read_problem(text).is_some()
        || front::properties(text).iter().any(|(key, value)| !plain(key) && !value.is_empty())
}

pub fn is_empty(text: &str) -> bool {
    let body = &text[markdown::front_matter(text)..];
    let mut lines = body.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return !properties_say_something(text);
    };
    let hashes = first.bytes().take_while(|b| *b == b'#').count();
    let heading = (1..=6).contains(&hashes) && (first.len() == hashes || first[hashes..].starts_with(' '));
    heading && lines.next().is_none() && !properties_say_something(text)
}

pub fn local_links(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for link in markdown::read(text).references.iter().filter(|link| link.style == LinkStyle::Markdown) {
        let path = link.target.split('?').next().unwrap_or_default();
        let name = path.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
        if !name.is_empty() && !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

fn files(vault: &Vault, live: &[&Note]) -> Vec<Finding> {
    let mut linked: HashSet<String> =
        live.iter().flat_map(|n| n.links.iter().map(|link| link.name().as_str().to_string())).collect();
    linked.extend(
        live.iter()
            .filter_map(|n| n.text())
            .filter(|text| text.contains("]("))
            .flat_map(local_links)
            .map(|name| key(&name)),
    );
    let mut found = Vec::new();
    for file in vault.files {
        if file.kind != FileKind::Document && !linked.contains(&file_key(&file.path)) {
            found.push(Finding::Unused { path: file.path.clone() });
        }
        if file.kind == FileKind::Picture && file.bytes > HEAVY {
            found.push(Finding::Heavy { path: file.path.clone(), bytes: file.bytes });
        }
    }
    found
}

fn is_dated(name: &str) -> bool {
    name.len() == 10 && name.char_indices().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
}

fn orphans(vault: &Vault, live: &[&Note]) -> Vec<Finding> {
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (i, note) in live.iter().enumerate() {
        by_name.entry(key(&note.name)).or_insert(i);
    }
    for (i, note) in live.iter().enumerate() {
        for alias in note.aliases.iter() {
            by_name.entry(key(alias)).or_insert(i);
        }
    }
    let files: HashSet<String> = vault.files.iter().map(|f| file_key(&f.path)).collect();
    let mut linked = vec![false; live.len()];
    for (i, note) in live.iter().enumerate() {
        for link in note.links.iter() {
            match by_name.get(link.as_str()).or_else(|| by_name.get(link.name().as_str())) {
                Some(&j) if j != i => {
                    linked[i] = true;
                    linked[j] = true;
                }
                _ if files.contains(link.name().as_str()) => linked[i] = true,
                _ => {}
            }
        }
    }
    let elsewhere = |note: &Note| conflict_of(&note.name).is_some() || note.text().is_some_and(is_empty);
    live.iter()
        .zip(linked)
        .filter(|(note, linked)| !linked && !is_dated(&note.name) && !elsewhere(note))
        .map(|(note, _)| Finding::Orphan { note: note.path.clone() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, time::SystemTime};

    fn note(path: &str, body: &str) -> Note {
        let path = PathBuf::from(path);
        let name = path.file_stem().unwrap().to_string_lossy().into();
        Note::from_text(name, path, SystemTime::UNIX_EPOCH, Arc::from(body), false)
    }

    fn file(path: &str, bytes: u64, kind: FileKind) -> File {
        File { path: PathBuf::from(path), bytes, kind }
    }

    fn templates(n: &Note) -> bool {
        n.path.starts_with("/v/Templates")
    }

    fn scan_of(notes: &[Note], files: &[File], dirs: &[PathBuf]) -> Vec<Finding> {
        scan(&Vault { notes, files, dirs, template: &templates })
    }

    fn of(found: &[Finding], kind: Kind) -> Vec<Finding> {
        found.iter().filter(|f| f.kind() == kind).cloned().collect()
    }

    #[test]
    fn finds_broken_links_with_their_line_and_closest_name() {
        let notes = [
            note(
                "/v/Recipes.md",
                "---\ntags: [x]\n---\n# Recipes\n\nsee [[Recpes]] and [[Groceries]]\n```\n[[Inside code]]\n```\n[[Nothing here|there]]\n",
            ),
            note("/v/Groceries.md", "# Groceries\n[[Recipes]]\n"),
            note("/v/Café.md", "# Café\n[[café menu]] [[Projects]] [[photo.png]] [[Recipes#Desserts]]\n"),
            note("/v/Café menu.md", "x [[Café]]"),
        ];
        let files = [file("/v/img/photo.png", 10, FileKind::Picture)];
        let dirs = [PathBuf::from("/v/Projects")];
        let broken = of(&scan_of(&notes, &files, &dirs), Kind::BrokenLink);
        assert_eq!(
            broken,
            [
                Finding::BrokenLink {
                    note: "/v/Recipes.md".into(),
                    row: 5,
                    target: "Recpes".into(),
                    closest: vec!["Recipes".into()]
                },
                Finding::BrokenLink {
                    note: "/v/Recipes.md".into(),
                    row: 9,
                    target: "Nothing here".into(),
                    closest: vec![]
                },
            ]
        );
        assert!(broken.iter().all(|f| matches!(f, Finding::BrokenLink { note, .. } if note.ends_with("Recipes.md"))));
    }

    #[test]
    fn closest_names_fold_case_and_accents_and_keep_ties() {
        let names = ["Résumé", "Resumes", "Project", "Projects", "Journal"];
        assert_eq!(closest("resume", names), ["Résumé"]);
        assert_eq!(closest("Projct", names), ["Project"]);
        assert_eq!(closest("Projectz", names), ["Project", "Projects"]);
        assert!(closest("Naïve", names).is_empty());
        assert!(closest("ab", ["xy"]).is_empty());
        assert_eq!(edits("cat", "cats"), 1);
        assert_eq!(edits("kitten", "sitting"), 3);
    }

    #[test]
    fn a_link_to_a_template_is_its_own_finding() {
        let notes = [note("/v/Templates/Meeting.md", "# {{title}}"), note("/v/Monday.md", "# Monday\n[[Meeting]]\n")];
        let found = scan_of(&notes, &[], &[]);
        assert_eq!(
            of(&found, Kind::TemplateLink),
            [Finding::TemplateLink {
                note: "/v/Monday.md".into(),
                row: 1,
                target: "Meeting".into(),
                template: "/v/Templates/Meeting.md".into()
            }]
        );
        assert!(of(&found, Kind::BrokenLink).is_empty());
        assert!(found.iter().all(|f| place(f).0 != Path::new("/v/Templates/Meeting.md")));
    }

    #[test]
    fn same_name_or_alias_in_several_notes() {
        let notes = [
            note("/v/a/Cafés.md", "# Cafés\n[[b]]"),
            note("/v/b/cafés.md", "# cafés\n"),
            note("/v/Applet.md", "---\naliases: [Stacks, App]\n---\n# Applet\n"),
            note("/v/App.md", "# App\n"),
            note("/v/Alone.md", "---\naliases: [Alone]\n---\n"),
        ];
        assert_eq!(
            of(&scan_of(&notes, &[], &[]), Kind::SameName),
            [
                Finding::SameName { name: "app".into(), notes: vec!["/v/App.md".into(), "/v/Applet.md".into()] },
                Finding::SameName {
                    name: "cafés".into(), notes: vec!["/v/a/Cafés.md".into(), "/v/b/cafés.md".into()]
                },
            ]
        );
    }

    #[test]
    fn knows_the_conflict_copies_git_writes() {
        assert_eq!(conflict_of("Note (conflict 2026-10-09 laptop)"), Some("Note"));
        assert_eq!(conflict_of("Note (conflict 2026-10-09)"), Some("Note"));
        assert_eq!(conflict_of("Note (conflict 2026-10-09 pc) 2"), Some("Note"));
        assert_eq!(conflict_of("My (project) (conflict 2026-10-09 pc)"), Some("My (project)"));
        assert_eq!(conflict_of("Note (conflict yesterday)"), None);
        assert_eq!(conflict_of("Note (conflict 2026-10-09) again"), None);
        assert_eq!(conflict_of(" (conflict 2026-10-09)"), None);
        let notes = [
            note("/v/Note.md", "# Note\n"),
            note("/v/Note (conflict 2026-10-09 pc).md", "# Note\n"),
            note("/v/Part (conflict 2026-10-09).md", ""),
        ];
        let files = [file("/v/a (conflict 2026-10-09 pc).png", 1, FileKind::Picture)];
        assert_eq!(
            of(&scan_of(&notes, &files, &[]), Kind::Conflict),
            [
                Finding::Conflict {
                    copy: "/v/Note (conflict 2026-10-09 pc).md".into(),
                    original: Some("/v/Note.md".into())
                },
                Finding::Conflict { copy: "/v/Part (conflict 2026-10-09).md".into(), original: None },
                Finding::Conflict { copy: "/v/a (conflict 2026-10-09 pc).png".into(), original: None },
            ]
        );
    }

    #[test]
    fn front_matter_that_cannot_be_read() {
        assert_eq!(bad_front_matter("# No front matter\n"), None);
        assert_eq!(bad_front_matter("---\ntags: [a]\naliases:\n  - b\n- c\n# note\n\n---\ntext"), None);
        assert_eq!(bad_front_matter("---\ntags: [a]\nno key\n---\n"), Some(2));
        assert_eq!(bad_front_matter("---\ntags: a\n\nend without closing\n"), Some(0));
        let notes = [note("/v/Broken.md", "---\ntitle: a\noops\n---\n# Broken\ntext [[Broken]]")];
        assert_eq!(
            of(&scan_of(&notes, &[], &[]), Kind::BadFrontMatter),
            [Finding::BadFrontMatter { note: "/v/Broken.md".into(), row: 2 }]
        );
    }

    #[test]
    fn empty_means_nothing_past_the_title() {
        assert!(is_empty(""));
        assert!(is_empty("\n\n  \n"));
        assert!(is_empty("# Title\n\n"));
        assert!(is_empty("---\ntags: [a]\n---\n## Title\n"));
        assert!(!is_empty("# Title\none line\n"));
        assert!(!is_empty("one line without a title"));
        assert!(!is_empty("#tag"));
    }

    #[test]
    fn a_note_whose_properties_say_something_is_not_empty() {
        let text = "---\ncitekey: clark1998\ntitle: The Extended Mind\nauthors: [Andy Clark]\nyear: 1998\n---\n";
        let found = scan_of(&[note("/v/References/clark1998.md", text)], &[], &[]);
        assert!(of(&found, Kind::Empty).is_empty(), "{found:?}");
        assert!(!is_empty("---\nauthor: Clark\n---\n# Title\n"));
        assert!(!is_empty("---\nsource: \"[[Clark\n---\n"), "properties that cannot be read may say something");
        assert!(is_empty("---\nTitle: x\nTags: [a]\nalias: y\ncreated: 2026-01-02\nsource:\nauthors: []\n---\n"));
        assert!(is_empty("---\n---\n"));
    }

    #[test]
    fn unused_and_heavy_files() {
        let notes = [
            note("/v/Album.md", "# Album\n![](img/sea%20view.png)\n![[plan.pdf]]\n"),
            note(
                "/v/Review.md",
                "# Review\nSee [the report](docs/Report.pdf \"title\") and [the site](https://x.org/a.zip).\n",
            ),
        ];
        let files = [
            file("/v/img/sea view.png", HEAVY + 1, FileKind::Picture),
            file("/v/img/forgotten.jpg", 10, FileKind::Picture),
            file("/v/plan.pdf", HEAVY * 10, FileKind::Attachment),
            file("/v/doc.zip", 1, FileKind::Attachment),
            file("/v/a.zip", 1, FileKind::Attachment),
            file("/v/docs/report.pdf", 1, FileKind::Attachment),
            file("/v/budget.csv", 1, FileKind::Document),
            file("/v/Diagram.svg", 1, FileKind::Document),
        ];
        let found = scan_of(&notes, &files, &[]);
        assert_eq!(
            of(&found, Kind::Unused),
            [
                Finding::Unused { path: "/v/a.zip".into() },
                Finding::Unused { path: "/v/doc.zip".into() },
                Finding::Unused { path: "/v/img/forgotten.jpg".into() }
            ]
        );
        assert_eq!(of(&found, Kind::Heavy), [Finding::Heavy { path: "/v/img/sea view.png".into(), bytes: HEAVY + 1 }]);
    }

    #[test]
    fn orphans_have_no_link_in_or_out() {
        let notes = [
            note("/v/A.md", "# A\n[[B]]\n"),
            note("/v/B.md", "# B\n"),
            note("/v/C.md", "# C\n![[c.png]]\n"),
            note("/v/Alias.md", "---\naliases: [Nickname]\n---\n# Alias\n"),
            note("/v/D.md", "# D\n[[nickname]] [[D]] [[nowhere at all]]\n"),
            note("/v/Alone.md", "# Alone\n[[Alone]]\n"),
            note("/v/2026-10-09.md", "# 2026-10-09\n"),
            note("/v/Empty.md", "# Empty\n"),
            note("/v/B (conflict 2026-10-09 pc).md", "# B\nother\n"),
        ];
        let files = [file("/v/c.png", 1, FileKind::Picture)];
        assert_eq!(of(&scan_of(&notes, &files, &[]), Kind::Orphan), [Finding::Orphan { note: "/v/Alone.md".into() }]);
    }

    #[test]
    fn reads_the_files_of_plain_markdown_links() {
        let text = "---\nlink: [x](front.pdf)\n---\n[a](Folder/My%20File.PDF) [b](<with spaces.zip>) [c](c.txt#part)\n```\n[d](code.pdf)\n```\n[e](https://site.org/e.pdf) [f](mailto:a@b.c) ![g](img/g.png)\n";
        assert_eq!(local_links(text), ["my file.pdf", "with spaces.zip", "c.txt", "g.png"]);
    }

    #[test]
    fn counts_broken_links_from_the_index() {
        let notes = [
            note("/v/A.md", "# A\n[[B]] [[Missing]] [[missing]] [[Meeting]] [[photo.png]]\n"),
            note("/v/B.md", "# B\n[[Other missing]]\n"),
            note("/v/Templates/Meeting.md", "# {{title}}\n"),
        ];
        let files = [file("/v/photo.png", 1, FileKind::Picture)];
        let vault = Vault { notes: &notes, files: &files, dirs: &[], template: &templates };
        assert_eq!(broken_count(&vault), 2);
        assert_eq!(broken_count(&vault), of(&scan(&vault), Kind::BrokenLink).len());
    }

    #[test]
    fn findings_come_by_kind_with_their_counts() {
        let notes = [note("/v/Empty.md", ""), note("/v/Link.md", "# Link\n[[Empty]] [[Missing]] [[Other missing]]")];
        let found = scan_of(&notes, &[], &[]);
        assert_eq!(counts(&found), [(Kind::BrokenLink, 2), (Kind::Empty, 1)]);
    }

    #[test]
    fn fix_all_relinks_once_per_note() {
        let notes = [
            note("/v/Recipes.md", "# Recipes\n"),
            note("/v/Project.md", "# Project\n"),
            note("/v/Projects.md", "# Projects\n"),
            note("/v/Monday.md", "# Monday\n[[Recpes|to cook]] then [[Recpes]]\n[[Projectz]]\n[[recpes#Dessert]]\n"),
        ];
        let found = scan_of(&notes, &[], &[]);
        let relinks = safe_relinks(&found);
        assert_eq!(
            relinks,
            [(
                PathBuf::from("/v/Monday.md"),
                vec![("Recpes".into(), "Recipes".into()), ("recpes".into(), "Recipes".into())]
            )]
        );
        assert_eq!(
            apply_relinks(notes[3].text().unwrap(), &relinks[0].1).as_deref(),
            Some("# Monday\n[[Recipes|to cook]] then [[Recipes]]\n[[Projectz]]\n[[Recipes#Dessert]]\n")
        );
        assert_eq!(apply_relinks("nothing", &relinks[0].1), None);
    }

    #[test]
    fn removing_the_brackets_keeps_what_was_shown() {
        let text = "# N\n[[Missing|seen here]], [[missing#Part]] and [[Other]]\n![[Missing]]\n";
        assert_eq!(
            unbracket(text, 1, "Missing").as_deref(),
            Some("# N\nseen here, missing#Part and [[Other]]\n![[Missing]]\n")
        );
        assert_eq!(unbracket(text, 2, "Missing"), None);
        assert_eq!(unbracket(text, 0, "Missing"), None);
    }
}
