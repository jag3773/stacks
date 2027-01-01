use logic::path::VaultPath;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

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
    pub fn keep(&mut self, note: VaultPath) -> Ticket {
        self.kept = Some(note);
        self.plan = None;
        self.count += 1;
        Ticket(self.count)
    }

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

    pub fn plan(&self) -> Option<&P> {
        self.plan.as_ref()
    }
}
