//! A device that can be killed: what its doors share to all fail from the same moment on.

use std::sync::{Arc, Mutex, PoisonError};

/// The power of a device. Given to its bucket, its folder, its state and its keys, it counts the changes they make
/// between them, and cuts all four after the n-th. Clones are the same power.
#[derive(Clone, Debug, Default)]
pub struct Power(Arc<Mutex<Inside>>);

#[derive(Debug, Default)]
struct Inside {
    changes: usize,
    /// How many more may be made; `None`: no cut is planned.
    left: Option<usize>,
}

/// Why everything fails once the power is cut. It is never worth another try.
pub const CUT: &str = "the power was cut";

impl Power {
    pub fn new() -> Power {
        Power::default()
    }

    /// Lets `changes` more be made, whole, then cuts: a kill just after the last of them. 0 cuts now.
    pub fn cut_after(&self, changes: usize) {
        self.with(|inside| inside.left = Some(changes));
    }

    pub fn cut(&self) {
        self.cut_after(0);
    }

    /// The device starts again. What is planned is forgotten, what was done stays done.
    pub fn restore(&self) {
        self.with(|inside| inside.left = None);
    }

    pub fn is_on(&self) -> bool {
        self.with(|inside| inside.left != Some(0))
    }

    /// The changes made since the beginning. One refused (a taken name, a file that changed) is not one.
    pub fn changes(&self) -> usize {
        self.with(|inside| inside.changes)
    }

    /// One change is about to be made; false if it cannot be.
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
