//! What to do with a path, from three versions of it: the folder's, the log's, and the one they last had in common.
//! Every case is in `decide`, and nowhere else.

/// What is known of a path. `H` is the hash of a content; `None` means the file is not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known<H> {
    /// In the folder.
    pub local: Option<H>,
    /// When the folder and the log last agreed. `None`: never, or not remembered.
    pub agreed: Option<H>,
    /// The newest in the log.
    pub remote: Option<H>,
    /// What the log's file held when it was deleted there, if that deletion was not seen to here yet. Given for one that
    /// was, a file its user took back from the trash would go there again.
    pub buried: Option<H>,
}

/// What to do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Both sides hold the same, or nothing: only remember it.
    Agree,
    /// The log is ahead: its version takes the place of the folder's, which still holds what was agreed, or nothing.
    Fetch,
    /// Deleted on another device, and untouched here: to the trash.
    Trash,
    /// The folder is ahead: its version goes to the log.
    Send,
    /// Deleted here: the log is told.
    SendDeletion,
    /// Both changed since they agreed: a text is merged with the agreed version as its base, anything else is kept twice.
    Merge,
    /// Both differ and nothing tells what they had in common: both are kept.
    KeepBoth,
}

pub fn decide<H: PartialEq>(known: &Known<H>) -> Action {
    let Known { local, agreed, remote, buried } = known;
    match (local, remote) {
        _ if local == remote => Action::Agree,
        // A memory that was lost says nothing of a file missing here: it comes back.
        (None, Some(_)) if agreed != remote => Action::Fetch,
        (None, _) => Action::SendDeletion,
        // Deleted there. Without a memory, the deleted content tells whether this file is that one.
        (Some(_), None) if agreed.is_some() && local == agreed => Action::Trash,
        (Some(_), None) if agreed.is_none() && buried.is_some() && local == buried => Action::Trash,
        (Some(_), None) => Action::Send,
        (Some(_), Some(_)) if local == agreed => Action::Fetch,
        (Some(_), Some(_)) if remote == agreed => Action::Send,
        (Some(_), Some(_)) if agreed.is_some() => Action::Merge,
        (Some(_), Some(_)) => Action::KeepBoth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(local: u8, agreed: u8, remote: u8, buried: u8) -> Action {
        let some = |n: u8| (n > 0).then_some(n);
        decide(&Known { local: some(local), agreed: some(agreed), remote: some(remote), buried: some(buried) })
    }

    /// Contents are 1, 2 and 3; 0 is no file.
    #[test]
    fn every_case_has_its_answer() {
        for (case, action) in [
            ((1, 1, 1, 0), Action::Agree),
            ((0, 0, 0, 0), Action::Agree),
            ((0, 1, 0, 1), Action::Agree),
            ((2, 1, 2, 0), Action::Agree),
            ((1, 1, 2, 0), Action::Fetch),
            ((0, 0, 1, 0), Action::Fetch),
            // Deleted here, changed there: the change wins.
            ((0, 1, 2, 0), Action::Fetch),
            ((0, 1, 1, 0), Action::SendDeletion),
            ((1, 1, 0, 1), Action::Trash),
            // Changed here, deleted there: the change wins.
            ((2, 1, 0, 1), Action::Send),
            ((1, 0, 0, 0), Action::Send),
            ((2, 1, 1, 0), Action::Send),
            ((2, 1, 3, 0), Action::Merge),
            ((1, 0, 2, 0), Action::KeepBoth),
            // The memory was lost: the deleted file is known by its content, another one is new.
            ((1, 0, 0, 1), Action::Trash),
            ((2, 0, 0, 1), Action::Send),
        ] {
            assert_eq!(of(case.0, case.1, case.2, case.3), action, "{case:?}");
        }
    }

    /// Whatever the three versions: a deletion needs a memory or a grave, and what only this side has is never dropped.
    #[test]
    fn nothing_is_lost_in_any_case() {
        for n in 0..256u16 {
            let [l, a, r, b] = [n & 3, n >> 2 & 3, n >> 4 & 3, n >> 6 & 3].map(|n| n as u8);
            match of(l, a, r, b) {
                Action::SendDeletion => assert!(l == 0 && a == r && a != 0),
                Action::Trash => assert!(r == 0 && (l == a || (a == 0 && l == b))),
                Action::Fetch => assert!(l == 0 || l == a, "{l}{a}{r}{b}: an edit would be lost"),
                Action::Send => assert!(r == 0 || r == a, "{l}{a}{r}{b}: an edit there would be lost"),
                Action::Agree => assert_eq!(l, r),
                Action::Merge | Action::KeepBoth => assert!(l != 0 && r != 0 && l != r && l != a && r != a),
            }
        }
    }
}
