//! Which of several duplicates to keep, while the preview of each choice takes its time.

use logic::path::VaultPath;

/// The number of a choice: its preview comes back with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

/// The note to keep and the plan for it. A plan made for an earlier choice is never offered: it would merge
/// into a note the user no longer means.
#[derive(Clone, Debug)]
pub struct MergeChoice<P> {
    kept: Option<VaultPath>,
    plan: Option<P>,
    count: u64,
}

impl<P> Default for MergeChoice<P> {
    fn default() -> Self {
        MergeChoice { kept: None, plan: None, count: 0 }
    }
}

impl<P> MergeChoice<P> {
    /// Chooses the note to keep. The plan is withdrawn until the one of this choice is ready.
    pub fn keep(&mut self, note: VaultPath) -> Ticket {
        self.kept = Some(note);
        self.plan = None;
        self.count += 1;
        Ticket(self.count)
    }

    /// Takes the plan of a choice; it says whether that choice is still the one.
    pub fn ready(&mut self, ticket: Ticket, plan: P) -> bool {
        let current = ticket.0 == self.count;
        if current {
            self.plan = Some(plan);
        }
        current
    }

    pub fn kept(&self) -> Option<&VaultPath> {
        self.kept.as_ref()
    }

    /// The plan the user may accept, once it is ready.
    pub fn plan(&self) -> Option<&P> {
        self.plan.as_ref()
    }
}
