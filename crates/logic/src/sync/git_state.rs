use crate::lang::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    Bisect,
    Locked,
}

impl Busy {
    pub fn text(self) -> &'static str {
        match self {
            Busy::Merge => tr("a git merge is in progress", "une fusion git est en cours"),
            Busy::Rebase => tr("a git rebase is in progress", "un rebase git est en cours"),
            Busy::CherryPick => tr("a git cherry-pick is in progress", "un cherry-pick git est en cours"),
            Busy::Revert => tr("a git revert is in progress", "un revert git est en cours"),
            Busy::Bisect => tr("a git bisect is in progress", "un bisect git est en cours"),
            Busy::Locked => tr("git is at work in this folder", "git travaille dans ce dossier"),
        }
    }
}

const SIGNS: [(&str, Busy); 7] = [
    ("rebase-merge", Busy::Rebase),
    ("rebase-apply", Busy::Rebase),
    ("MERGE_HEAD", Busy::Merge),
    ("CHERRY_PICK_HEAD", Busy::CherryPick),
    ("REVERT_HEAD", Busy::Revert),
    ("BISECT_LOG", Busy::Bisect),
    ("index.lock", Busy::Locked),
];

pub fn busy<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<Busy> {
    let first = names.into_iter().filter_map(|name| SIGNS.iter().position(|(sign, _)| *sign == name)).min();
    first.map(|i| SIGNS[i].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_repository_is_not_busy() {
        let quiet = ["HEAD", "ORIG_HEAD", "FETCH_HEAD", "index", "objects", "refs", "merge_head", "MERGE_MSG"];
        assert_eq!(busy(quiet), None);
        assert_eq!(busy([]), None);
    }

    #[test]
    fn each_operation_is_known_by_what_it_leaves() {
        for (sign, operation) in SIGNS {
            assert_eq!(busy(["HEAD", sign, "index"]), Some(operation), "{sign}");
            assert!(!operation.text().is_empty());
        }
    }

    #[test]
    fn a_rebase_is_named_before_the_steps_it_is_made_of() {
        assert_eq!(busy(["CHERRY_PICK_HEAD", "index.lock", "rebase-merge"]), Some(Busy::Rebase));
        assert_eq!(busy(["index.lock", "MERGE_HEAD"]), Some(Busy::Merge));
    }
}
