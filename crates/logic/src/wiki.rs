//! What a `[[link]]` means in a vault: which note it names, which notes point back at one,
//! and when a rename must leave the links alone. Pure: the shell does the writing.

use std::{collections::HashMap, path::Path};

use super::markdown::{self, Link};
use super::note::{Note, NoteKey};

/// The note a link points to, `Note`, `Folder/Note` or `Note.md`: by its name or the end of its path first,
/// otherwise by an alias. When several answer, the one nearest the top of the vault (`Note::rank`).
/// A template answers no link (`template` says which notes are templates).
pub fn resolve<'a>(notes: &'a [Note], name: &str, template: impl Fn(&Note) -> bool) -> Option<&'a Note> {
    let wanted = NoteKey::of(name);
    let first = |answers: &dyn Fn(&Note) -> bool| {
        notes.iter().filter(|n| answers(n) && !template(n)).min_by(|a, b| a.rank().cmp(&b.rank()))
    };
    first(&|n| n.named(&wanted)).or_else(|| first(&|n| n.answers(&wanted)))
}

/// `resolve` for a link in the note at `from`: `./` and `../` start from its folder.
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

/// Every key a `[[link]]` can use (lowercase name or alias) with the position of the note it
/// reaches, in the order of `resolve`: a name before an alias, the first by `Note::rank` on a tie.
pub fn by_key<'a>(notes: impl Iterator<Item = &'a Note> + Clone) -> HashMap<NoteKey, usize> {
    let mut ranked: Vec<(usize, &Note)> = notes.enumerate().collect();
    ranked.sort_by(|(_, a), (_, b)| a.rank().cmp(&b.rank()));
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

/// Backlinks: the notes with a link to note `target`, by name order. When two notes have the same name, its plain
/// name targets the first (`Note::rank`), and the other is only reached by a path.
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

/// First line of `body` with a link to note `aimed` (its name, its path or an alias).
pub fn link_line<'a>(body: &'a str, aimed: &Note) -> Option<&'a str> {
    let hit = |link: &Link| match link {
        Link::Wiki(name) => aimed.answers(&NoteKey::of(name)),
        // As the index keeps it: by its file.
        Link::File(path) => aimed.answers(&NoteKey::of(path.split('#').next().unwrap_or_default()).name()),
        _ => false,
    };
    body.lines().find(|line| line.contains('[') && markdown::links(line).iter().any(|(_, link)| hit(link)))
}

/// The notes whose links must be rewritten when `old` is renamed `new`.
/// `None` when the links stay as they are: the two names match ignoring case, or another
/// note is still called `old` (the links may be meant for it). The renamed note itself must
/// already bear `new` in `notes`.
pub fn relink_set<'a>(notes: &'a [Note], old: &str, new: &str) -> Option<Vec<&'a Note>> {
    let key = NoteKey::of(old);
    if key == NoteKey::of(new) || notes.iter().any(|n| NoteKey::of(&n.name) == key) {
        return None;
    }
    Some(notes.iter().filter(|n| n.links.iter().any(|link| link.may_mean(&key))).collect())
}

/// Where the note that `link` names would be created, from a note of the folder `from`: its folder, from the top of the
/// vault (`None` when the link gives none), and its name. `None` if the link leads out of the vault or names nothing.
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
            vec![note("Cible", &[]), note("b", &["cible"]), note("A", &["cible", "b"]), note("Seule", &["cible"])];
        notes[3].path = PathBuf::from("/v/sous/Cible.md");
        notes[3].name = "Cible".into();
        let names =
            |target: &str| backlinks(&notes, Path::new(target)).iter().map(|n| n.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("/v/Cible.md"), ["A", "b", "Cible"]);
        assert_eq!(names("/v/b.md"), ["A"]);
        // A second note with the same name: links target the first.
        assert!(names("/v/sous/Cible.md").is_empty() && names("/v/absente.md").is_empty());
        let body = "# A\n[[autre]] et [[Cible]]x\n| t | [[cible|alias]] |\n";
        assert_eq!(link_line(body, &notes[0]), Some("[[autre]] et [[Cible]]x"));
        assert_eq!(link_line("un [[Cible|alias]] là", &notes[0]), Some("un [[Cible|alias]] là"));
        assert_eq!(link_line(body, &notes[1]), None);
        // A front matter alias counts as the name.
        let mut notes = vec![note("Appli", &[]), note("Journal", &["stacks app"])];
        notes[0].aliases = vec!["Stacks App".into()].into();
        assert_eq!(backlinks(&notes, Path::new("/v/Appli.md")).len(), 1);
        assert_eq!(link_line("vu [[stacks app]]", &notes[0]), Some("vu [[stacks app]]"));
    }

    #[test]
    fn keys_follow_resolve_order() {
        let mut notes = vec![note("Autre", &[]), note("Cible", &[]), note("Cible", &[])];
        notes[0].aliases = vec!["Cible".into(), "Pseudo".into()].into();
        notes[1].aliases = vec!["pseudo".into()].into();
        let keys = by_key(notes.iter());
        // The name of a note beats the alias of another, whatever their order; the first of two names wins.
        assert_eq!(keys[&NoteKey::of("cible")], 1);
        // Two aliases alike: the first note.
        assert_eq!(keys[&NoteKey::of("pseudo")], 0);
        for key in ["cible", "pseudo", "autre"] {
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
        let mut notes = vec![note("Réunion", &[]), note("Journal", &[]), note("Modèle", &[])];
        notes[2].path = PathBuf::from("/v/Templates/Réunion.md");
        notes[2].name = "Réunion".into();
        notes[2].aliases = vec!["modele".into()].into();
        let template = |n: &Note| n.path.starts_with("/v/Templates");
        // The note wins over a template of the same name. An alias of the template answers nothing.
        assert_eq!(resolve(&notes, "réunion", template).map(|n| n.path.clone()), Some(PathBuf::from("/v/Réunion.md")));
        assert!(resolve(&notes, "modele", template).is_none());
        notes[1].aliases = vec!["carnet".into()].into();
        assert_eq!(resolve(&notes, "carnet", template).unwrap().name, "Journal");
        // The name wins over an alias of another note.
        notes[0].aliases = vec!["autre".into()].into();
        assert_eq!(resolve(&notes, "Réunion", template).unwrap().name, "Réunion");
        assert_eq!(resolve(&notes, "autre", |_| false).unwrap().name, "Réunion");
        assert!(resolve(&notes, "absente", template).is_none());
        // Alone, a template of that name answers no link.
        let only = vec![notes.pop().unwrap()];
        assert!(resolve(&only, "Réunion", template).is_none());
    }

    #[test]
    fn a_path_picks_one_of_two_namesakes() {
        let mut notes = vec![
            note("Cible", &[]),
            note("Cible", &[]),
            note("Vers b", &["b/cible"]),
            note("Vers le nom", &["Cible.md"]),
        ];
        notes[0].path = PathBuf::from("/v/deep/b/Cible.md");
        notes[1].path = PathBuf::from("/v/a/Cible.md");
        let to = |name: &str| resolve(&notes, name, |_| false).map(|n| n.path.to_string_lossy().to_string());
        // The nearest to the top, whatever the order of the notes.
        assert_eq!(to("Cible").as_deref(), Some("/v/a/Cible.md"));
        assert_eq!(by_key(notes.iter())[&NoteKey::of("cible")], 1);
        for path in ["b/Cible", "deep/b/cible.md", "/deep/b/Cible"] {
            assert_eq!(to(path).as_deref(), Some("/v/deep/b/Cible.md"), "{path}");
        }
        assert_eq!((to("c/Cible"), to("eep/b/Cible")), (None, None));
        let from = |name: &str| {
            let found = resolve_from(&notes, name, Some(Path::new("/v/deep/x.md")), |_| false);
            found.map(|n| n.path.to_string_lossy().to_string())
        };
        assert_eq!(from("../a/Cible.md"), to("Cible"));
        assert_eq!(from("./b/cible"), to("b/Cible"));
        assert_eq!((from("./Cible"), from("Cible")), (None, to("Cible")));
        let back = |path: &str| backlinks(&notes, Path::new(path)).iter().map(|n| n.name.clone()).collect::<Vec<_>>();
        assert_eq!(
            (back("/v/deep/b/Cible.md"), back("/v/a/Cible.md")),
            (vec!["Vers b".into()], vec!["Vers le nom".into()])
        );
        assert_eq!(link_line("x\n[t](b/Cible.md#y)", &notes[0]), Some("[t](b/Cible.md#y)"));
        assert_eq!(relink_set(&notes[2..], "Cible", "Neuf").unwrap().len(), 2);
    }

    #[test]
    fn leaves_links_when_the_old_name_remains() {
        let notes = vec![note("Nouveau", &[]), note("Ancien", &[]), note("Autre", &["ancien"])];
        assert!(relink_set(&notes, "Ancien", "Nouveau").is_none());
        assert!(relink_set(&notes, "Nouveau", "nouveau").is_none());
        let notes = vec![note("Nouveau", &[]), note("Autre", &["ancien"])];
        let set = relink_set(&notes, "Ancien", "Nouveau").unwrap();
        assert_eq!(set.len(), 1);
        assert_eq!(set[0].name, "Autre");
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
