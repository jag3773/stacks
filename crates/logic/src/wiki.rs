use std::{collections::HashMap, path::Path};

use super::markdown::{self, Link};
use super::note::{Note, NoteKey};

pub fn resolve<'a>(notes: &'a [Note], name: &str, template: impl Fn(&Note) -> bool) -> Option<&'a Note> {
    let wanted = NoteKey::of(name);
    let first = |answers: &dyn Fn(&Note) -> bool| {
        notes.iter().filter(|n| answers(n) && !template(n)).min_by(|a, b| a.rank().cmp(&b.rank()))
    };
    first(&|n| n.named(&wanted)).or_else(|| first(&|n| n.answers(&wanted)))
}

pub fn resolve_from<'a>(
    notes: &'a [Note],
    name: &str,
    from: Option<&Path>,
    template: impl Fn(&Note) -> bool,
) -> Option<&'a Note> {
    let relative = name.starts_with("./") || name.starts_with("../");
    let Some(folder) = from.and_then(Path::parent).filter(|_| relative) else { return resolve(notes, name, template) };
    let mut path = folder.to_path_buf();
    for part in name.split('/').filter(|part| !matches!(*part, "" | ".")) {
        if part == ".." {
            path.pop();
        } else {
            path.push(part);
        }
    }
    let wanted = NoteKey::of(&path.to_string_lossy());
    notes.iter().find(|note| NoteKey::of(&note.path.to_string_lossy()) == wanted)
}

pub fn by_key<'a>(notes: impl Iterator<Item = &'a Note> + Clone) -> HashMap<NoteKey, usize> {
    let mut ranked: Vec<(usize, &Note)> = notes.enumerate().collect();
    ranked.sort_by_cached_key(|(_, note)| note.rank());
    let mut keys = HashMap::with_capacity(ranked.len());
    for (i, note) in &ranked {
        keys.entry(NoteKey::of(&note.name)).or_insert(*i);
    }
    for (i, note) in &ranked {
        for alias in note.aliases.iter() {
            keys.entry(NoteKey::of(alias)).or_insert(*i);
        }
    }
    keys
}

pub fn backlinks<'a>(notes: &'a [Note], target: &Path) -> Vec<&'a Note> {
    let Some(aimed) = notes.iter().find(|note| note.path == target) else {
        return Vec::new();
    };
    let key = NoteKey::of(&aimed.name);
    let first = !notes.iter().any(|note| NoteKey::of(&note.name) == key && note.rank() < aimed.rank());
    let hit = |link: &NoteKey| if *link == key { first } else { aimed.answers(link) };
    let mut found: Vec<&Note> = notes.iter().filter(|note| note.path != target && note.links.iter().any(hit)).collect();
    found.sort_by_cached_key(|note| note.name.to_lowercase());
    found
}

pub fn link_line<'a>(body: &'a str, aimed: &Note) -> Option<&'a str> {
    let hit = |link: &Link| match link {
        Link::Wiki(name) => aimed.answers(&NoteKey::of(name)),
        Link::File(path) => aimed.answers(&NoteKey::of(path.split('#').next().unwrap_or_default()).name()),
        _ => false,
    };
    body.lines().find(|line| line.contains('[') && markdown::links(line).iter().any(|(_, link)| hit(link)))
}

pub fn relink_set<'a>(notes: &'a [Note], old: &str, new: &str) -> Option<Vec<&'a Note>> {
    let key = NoteKey::of(old);
    if key == NoteKey::of(new) || notes.iter().any(|n| NoteKey::of(&n.name) == key) {
        return None;
    }
    Some(notes.iter().filter(|n| n.links.iter().any(|link| link.may_mean(&key))).collect())
}

pub fn birthplace(link: &str, from: &str) -> Option<(Option<String>, String)> {
    let link = if link.to_lowercase().ends_with(".md") { &link[..link.len() - ".md".len()] } else { link };
    let (folder, name) = match link.rsplit_once('/') {
        Some((folder, name)) => (Some(folder), name),
        None => (None, link),
    };
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let Some(folder) = folder else { return Some((None, name.to_string())) };
    let relative = link.starts_with("./") || link.starts_with("../");
    let mut parts: Vec<&str> =
        if relative { from.split('/').filter(|part| !part.is_empty()).collect() } else { Vec::new() };
    for part in folder.split('/').map(str::trim) {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()?),
            _ => parts.push(part),
        }
    }
    Some((Some(parts.join("/")), name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, sync::Arc, time::SystemTime};

    fn note(name: &str, links: &[&str]) -> Note {
        Note {
            name: name.into(),
            path: PathBuf::from(format!("/v/{name}.md")),
            tags: Arc::from([]),
            links: links.iter().map(|l| NoteKey::of(l)).collect(),
            aliases: Arc::from([]),
            mtime: SystemTime::UNIX_EPOCH,
            blank: true,
            body: None,
        }
    }

    #[test]
    fn lists_backlinks() {
        let mut notes =
            vec![note("Target", &[]), note("b", &["target"]), note("A", &["target", "b"]), note("Alone", &["target"])];
        notes[3].path = PathBuf::from("/v/sub/Target.md");
        notes[3].name = "Target".into();
        let names =
            |target: &str| backlinks(&notes, Path::new(target)).iter().map(|n| n.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("/v/Target.md"), ["A", "b", "Target"]);
        assert_eq!(names("/v/b.md"), ["A"]);
        assert!(names("/v/sub/Target.md").is_empty() && names("/v/absent.md").is_empty());
        let body = "# A\n[[other]] and [[Target]]x\n| t | [[target|alias]] |\n";
        assert_eq!(link_line(body, &notes[0]), Some("[[other]] and [[Target]]x"));
        assert_eq!(link_line("a [[Target|alias]] there", &notes[0]), Some("a [[Target|alias]] there"));
        assert_eq!(link_line(body, &notes[1]), None);
        let mut notes = vec![note("App", &[]), note("Journal", &["stacks app"])];
        notes[0].aliases = vec!["Stacks App".into()].into();
        assert_eq!(backlinks(&notes, Path::new("/v/App.md")).len(), 1);
        assert_eq!(link_line("seen [[stacks app]]", &notes[0]), Some("seen [[stacks app]]"));
    }

    #[test]
    fn keys_follow_resolve_order() {
        let mut notes = vec![note("Other", &[]), note("Target", &[]), note("Target", &[])];
        notes[0].aliases = vec!["Target".into(), "Nick".into()].into();
        notes[1].aliases = vec!["nick".into()].into();
        let keys = by_key(notes.iter());
        assert_eq!(keys[&NoteKey::of("target")], 1);
        assert_eq!(keys[&NoteKey::of("nick")], 0);
        for key in ["target", "nick", "other"] {
            assert_eq!(
                resolve(&notes, key, |_| false).map(|n| &n.path),
                Some(&notes[keys[&NoteKey::of(key)]].path),
                "{key}"
            );
        }
        assert!(by_key([].into_iter()).is_empty());
    }

    #[test]
    fn resolves_name_then_alias_and_skips_templates() {
        let mut notes = vec![note("Résumé", &[]), note("Journal", &[]), note("Sample", &[])];
        notes[2].path = PathBuf::from("/v/Templates/Résumé.md");
        notes[2].name = "Résumé".into();
        notes[2].aliases = vec!["sample".into()].into();
        let template = |n: &Note| n.path.starts_with("/v/Templates");
        assert_eq!(resolve(&notes, "résumé", template).map(|n| n.path.clone()), Some(PathBuf::from("/v/Résumé.md")));
        assert!(resolve(&notes, "sample", template).is_none());
        notes[1].aliases = vec!["logbook".into()].into();
        assert_eq!(resolve(&notes, "logbook", template).unwrap().name, "Journal");
        notes[0].aliases = vec!["other".into()].into();
        assert_eq!(resolve(&notes, "Résumé", template).unwrap().name, "Résumé");
        assert_eq!(resolve(&notes, "other", |_| false).unwrap().name, "Résumé");
        assert!(resolve(&notes, "absent", template).is_none());
        let only = vec![notes.pop().unwrap()];
        assert!(resolve(&only, "Résumé", template).is_none());
    }

    #[test]
    fn a_path_picks_one_of_two_namesakes() {
        let mut notes = vec![
            note("Target", &[]),
            note("Target", &[]),
            note("To b", &["b/target"]),
            note("To the name", &["Target.md"]),
        ];
        notes[0].path = PathBuf::from("/v/deep/b/Target.md");
        notes[1].path = PathBuf::from("/v/a/Target.md");
        let to = |name: &str| resolve(&notes, name, |_| false).map(|n| n.path.to_string_lossy().to_string());
        assert_eq!(to("Target").as_deref(), Some("/v/a/Target.md"));
        assert_eq!(by_key(notes.iter())[&NoteKey::of("target")], 1);
        for path in ["b/Target", "deep/b/target.md", "/deep/b/Target"] {
            assert_eq!(to(path).as_deref(), Some("/v/deep/b/Target.md"), "{path}");
        }
        assert_eq!((to("c/Target"), to("eep/b/Target")), (None, None));
        let from = |name: &str| {
            let found = resolve_from(&notes, name, Some(Path::new("/v/deep/x.md")), |_| false);
            found.map(|n| n.path.to_string_lossy().to_string())
        };
        assert_eq!(from("../a/Target.md"), to("Target"));
        assert_eq!(from("./b/target"), to("b/Target"));
        assert_eq!((from("./Target"), from("Target")), (None, to("Target")));
        let back = |path: &str| backlinks(&notes, Path::new(path)).iter().map(|n| n.name.clone()).collect::<Vec<_>>();
        assert_eq!(
            (back("/v/deep/b/Target.md"), back("/v/a/Target.md")),
            (vec!["To b".into()], vec!["To the name".into()])
        );
        assert_eq!(link_line("x\n[t](b/Target.md#y)", &notes[0]), Some("[t](b/Target.md#y)"));
        assert_eq!(relink_set(&notes[2..], "Target", "New").unwrap().len(), 2);
    }

    #[test]
    fn leaves_links_when_the_old_name_remains() {
        let notes = vec![note("New", &[]), note("Old", &[]), note("Other", &["old"])];
        assert!(relink_set(&notes, "Old", "New").is_none());
        assert!(relink_set(&notes, "New", "new").is_none());
        let notes = vec![note("New", &[]), note("Other", &["old"])];
        let set = relink_set(&notes, "Old", "New").unwrap();
        assert_eq!(set.len(), 1);
        assert_eq!(set[0].name, "Other");
    }

    #[test]
    fn a_missing_note_is_born_in_the_folder_its_link_names() {
        let born = |link: &str| {
            birthplace(link, "a/b").map(|(folder, name)| format!("{}|{name}", folder.as_deref().unwrap_or("-")))
        };
        for (link, wanted) in [
            ("Note", "-|Note"),
            ("Note.md", "-|Note"),
            ("Ideas/Otto", "Ideas|Otto"),
            ("/Ideas/ Deep /Otto.MD", "Ideas/Deep|Otto"),
            ("./Otto", "a/b|Otto"),
            ("../c/Otto", "a/c|Otto"),
            ("/Otto", "|Otto"),
        ] {
            assert_eq!(born(link).as_deref(), Some(wanted), "{link}");
        }
        for link in ["", "Ideas/", "../../../x", "x/../../y", ".md"] {
            assert_eq!(born(link), None, "{link}");
        }
    }
}
