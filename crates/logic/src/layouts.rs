use std::path::Path;

use crate::vaults::{Session, read_session, relocate, write_session};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub session: Session,
}

const HEAD: &str = "layout ";

pub fn read(text: &str) -> Vec<Named> {
    let mut list: Vec<Named> = Vec::new();
    let mut parts: Vec<(&str, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        match (line.strip_prefix(HEAD), parts.last_mut()) {
            (Some(name), _) => parts.push((name.trim(), String::new())),
            (None, Some((_, session))) => session.push_str(line),
            (None, None) => {}
        }
    }
    for (name, session) in parts {
        if !name.is_empty() && list.iter().all(|known| known.name != name) {
            list.push(Named { name: name.to_string(), session: read_session(&session) });
        }
    }
    list
}

pub fn write(list: &[Named]) -> String {
    let text = |named: &Named| {
        let session = write_session(&named.session);
        let end = if session.ends_with('\n') { "" } else { "\n" };
        format!("{HEAD}{}\n{session}{end}", named.name.replace(['\n', '\r'], " ").trim())
    };
    list.iter().map(text).collect()
}

pub fn keep(list: &mut Vec<Named>, name: &str, session: Session) -> bool {
    let named = Named { name: name.to_string(), session };
    match list.iter_mut().find(|known| known.name.to_lowercase() == name.to_lowercase()) {
        Some(known) => {
            *known = named;
            true
        }
        None => {
            list.push(named);
            false
        }
    }
}

pub fn moved(list: Vec<Named>, old: &Path, new: &Path) -> Vec<Named> {
    list.into_iter().map(|named| Named { session: relocate(named.session, old, new), ..named }).collect()
}

pub fn size(session: &Session) -> (usize, usize) {
    let panes: Vec<&str> = session.panes.lines().skip(1).collect();
    (panes.len(), panes.iter().flat_map(|pane| pane.split('\t')).filter(|tab| !tab.is_empty()).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(panes: &str) -> Session {
        Session { panel: "tree split 238 0".into(), recent: Vec::new(), panes: panes.into() }
    }

    #[test]
    fn the_layouts_read_back_as_written() {
        let mut list = Vec::new();
        assert!(!keep(&mut list, "Lecture", session("v3 r 0.5 0 1\n*/v/a.md\t/v/layout b.md\n@graph\n")));
        assert!(!keep(&mut list, "Écrire", session("v3 0\n\n")));
        assert_eq!(read(&write(&list)), list);
        assert_eq!((size(&list[0].session), size(&list[1].session)), ((2, 3), (1, 0)));
        assert!(keep(&mut list, "lecture", session("v3 0\n*/v/a.md\n")));
        assert_eq!(list.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["lecture", "Écrire"]);
        let list = moved(list, Path::new("/v/a.md"), Path::new("/v/d/b.md"));
        assert_eq!(list[0].session.panes, "v3 0\n*/v/d/b.md\n");
    }

    #[test]
    fn a_damaged_file_keeps_what_can_be_read() {
        let list = read("lost\nlayout \npanel x\nlayout A\npanel p\npanes\nv3 0\nlayout A\npanel q\n");
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), list[0].session.panel.as_str()), ("A", "p"));
        assert!(read("").is_empty());
    }
}
