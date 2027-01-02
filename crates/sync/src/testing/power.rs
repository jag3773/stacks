use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone, Debug, Default)]
pub struct Power(Arc<Mutex<Inside>>);

#[derive(Debug, Default)]
struct Inside {
    changes: usize,
    left: Option<usize>,
}

pub const CUT: &str = "the power was cut";

impl Power {
    pub fn new() -> Power {
        Power::default()
    }

    pub fn cut_after(&self, changes: usize) {
        self.with(|inside| inside.left = Some(changes));
    }

    pub fn cut(&self) {
        self.cut_after(0);
    }

    pub fn restore(&self) {
        self.with(|inside| inside.left = None);
    }

    pub fn is_on(&self) -> bool {
        self.with(|inside| inside.left != Some(0))
    }

    pub fn changes(&self) -> usize {
        self.with(|inside| inside.changes)
    }

    pub(super) fn spend(&self) -> bool {
        self.with(|inside| {
            if inside.left == Some(0) {
                return false;
            }
            inside.left = inside.left.map(|left| left - 1);
            inside.changes += 1;
            true
        })
    }

    fn with<T>(&self, f: impl FnOnce(&mut Inside) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_goes_after_the_change_it_was_told() {
        let power = Power::new();
        assert!(power.spend());
        power.cut_after(2);
        assert!(power.is_on() && power.spend() && power.is_on() && power.clone().spend());
        assert!(!power.is_on() && !power.spend());
        assert_eq!(power.changes(), 3);
        power.restore();
        assert!(power.spend() && power.changes() == 4);
    }
}
