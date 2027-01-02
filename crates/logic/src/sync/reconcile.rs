#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known<H> {
    pub local: Option<H>,
    pub agreed: Option<H>,
    pub remote: Option<H>,
    pub buried: Option<H>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Agree,
    Fetch,
    Trash,
    Send,
    SendDeletion,
    Merge,
    KeepBoth,
}

pub fn decide<H: PartialEq>(known: &Known<H>) -> Action {
    let Known { local, agreed, remote, buried } = known;
    match (local, remote) {
        _ if local == remote => Action::Agree,
        (None, Some(_)) if agreed != remote => Action::Fetch,
        (None, _) => Action::SendDeletion,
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

    #[test]
    fn every_case_has_its_answer() {
        for (case, action) in [
            ((1, 1, 1, 0), Action::Agree),
            ((0, 0, 0, 0), Action::Agree),
            ((0, 1, 0, 1), Action::Agree),
            ((2, 1, 2, 0), Action::Agree),
            ((1, 1, 2, 0), Action::Fetch),
            ((0, 0, 1, 0), Action::Fetch),
            ((0, 1, 2, 0), Action::Fetch),
            ((0, 1, 1, 0), Action::SendDeletion),
            ((1, 1, 0, 1), Action::Trash),
            ((2, 1, 0, 1), Action::Send),
            ((1, 0, 0, 0), Action::Send),
            ((2, 1, 1, 0), Action::Send),
            ((2, 1, 3, 0), Action::Merge),
            ((1, 0, 2, 0), Action::KeepBoth),
            ((1, 0, 0, 1), Action::Trash),
            ((2, 0, 0, 1), Action::Send),
        ] {
            assert_eq!(of(case.0, case.1, case.2, case.3), action, "{case:?}");
        }
    }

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
