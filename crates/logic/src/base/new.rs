//! A new base: one table of the notes of a folder, with a few of the properties they have.

use super::starter::{list, lit, map, text, written};
use crate::path::VaultPath;

/// The text of a base that lists the notes under `folder`, the whole vault when it is the root. `properties` are
/// the columns after the name.
pub fn new_base(folder: &VaultPath, view: &str, properties: &[String]) -> String {
    let columns = properties.iter().map(|name| text(format!("note.{name}")));
    let order = list([text("file.name")].into_iter().chain(columns).collect());
    let views = ("views", list(vec![map([("type", text("table")), ("name", text(view)), ("order", order)])]));
    if folder.is_root() {
        return written(&map([views]));
    }
    let inside = text(format!("file.inFolder({})", lit(folder.as_str())));
    written(&map([("filters", map([("and", list(vec![inside]))])), views]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::{base_folder, parse_base};

    #[test]
    fn a_new_base_reads_back() {
        let folder = VaultPath::new("Été: \"notes\"/x").unwrap();
        let base = parse_base(&new_base(&folder, "Tableau", &["status".into(), "note: 1".into()])).unwrap();
        assert_eq!(base_folder(&base), Some(folder));
        assert_eq!(base.views[0].name, "Tableau");
        assert_eq!(base.views[0].order, ["file.name", "note.status", "note.note: 1"]);
        let whole = parse_base(&new_base(&VaultPath::default(), "Tableau", &[])).unwrap();
        assert_eq!((whole.filters, whole.views[0].order.len()), (None, 1));
    }
}
