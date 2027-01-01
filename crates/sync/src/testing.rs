//! Doors for tests: no disk, no network, and a clock and chance that do the same thing each time. Never for real use:
//! whoever knows the seed knows every key made from it.

mod bucket;
mod folder;
mod power;
mod stores;

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicI64, AtomicU64, Ordering},
    },
};

use futures::future::{self, BoxFuture};

use crate::{
    crypto::seal::Hasher,
    doors::{Chance, Clock},
};

pub use self::{
    bucket::{Fault, MemoryBucket},
    folder::MemoryFolder,
    power::Power,
    stores::{MemoryKeys, MemoryState},
};

/// Bytes that look like chance, and are the same for the same seed. Clones share one sequence.
#[derive(Clone, Debug)]
pub struct SeededChance {
    seed: u64,
    drawn: Arc<AtomicU64>,
}

impl SeededChance {
    pub fn new(seed: u64) -> SeededChance {
        SeededChance { seed, drawn: Arc::default() }
    }
}

impl Chance for SeededChance {
    fn fill(&self, bytes: &mut [u8]) -> io::Result<()> {
        for part in bytes.chunks_mut(32) {
            let n = self.drawn.fetch_add(1, Ordering::Relaxed);
            let mut hasher = Hasher::new();
            hasher.update(b"stacks test chance");
            hasher.update(&self.seed.to_le_bytes());
            hasher.update(&n.to_le_bytes());
            part.copy_from_slice(&hasher.finish().0[..part.len()]);
        }
        Ok(())
    }
}

/// A system that has no chance to give: whatever needs some must fail, and make nothing.
#[derive(Clone, Copy, Debug)]
pub struct NoChance;

impl Chance for NoChance {
    fn fill(&self, _: &mut [u8]) -> io::Result<()> {
        Err(io::Error::other("no chance to give"))
    }
}

/// A clock that moves only when told to, or when someone waits on it: then at once. Clones show the same time.
#[derive(Clone, Debug)]
pub struct FakeClock(Arc<AtomicI64>);

impl FakeClock {
    /// `now_ms`: milliseconds since 1970.
    pub fn new(now_ms: i64) -> FakeClock {
        FakeClock(Arc::new(AtomicI64::new(now_ms)))
    }

    pub fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::Relaxed);
    }

    pub fn set(&self, now_ms: i64) {
        self.0.store(now_ms, Ordering::Relaxed);
    }
}

impl Default for FakeClock {
    /// 2027-01-01, at midnight.
    fn default() -> FakeClock {
        FakeClock::new(1_798_761_600_000)
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::Relaxed)
    }

    /// The day in UTC, so that a test says the same everywhere.
    fn day(&self, at_ms: i64) -> String {
        let (year, month, day) = date(at_ms.div_euclid(86_400_000));
        format!("{year:04}-{month:02}-{day:02}")
    }

    fn sleep(&self, ms: u64) -> BoxFuture<'_, ()> {
        self.advance(i64::try_from(ms).unwrap_or(i64::MAX));
        Box::pin(future::ready(()))
    }
}

/// The date of a day counted from 1970-01-01. Years start in March here, so that the leap day ends one.
fn date(days: i64) -> (i64, i64, i64) {
    let since_year_0 = days + 719_468;
    let (era, day) = (since_year_0.div_euclid(146_097), since_year_0.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let from_march = (5 * day + 2) / 153;
    let month = if from_march < 10 { from_march + 3 } else { from_march - 9 };
    (era * 400 + year + i64::from(month <= 2), month, day - (153 * from_march + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_chance_repeats_itself_and_never_within_one_sequence() {
        let draw = |chance: &SeededChance| {
            let mut bytes = [0; 70];
            chance.fill(&mut bytes).unwrap();
            bytes
        };
        let (one, same, other) = (SeededChance::new(1), SeededChance::new(1), SeededChance::new(2));
        let first = draw(&one);
        assert_eq!(first, draw(&same));
        assert_ne!(first, draw(&other));
        assert_ne!(first, draw(&one.clone()), "a clone goes on, it does not start again");
        assert_ne!(first[..32], first[32..64]);
    }

    #[test]
    fn a_wait_on_the_fake_clock_moves_it_and_ends_at_once() {
        let clock = FakeClock::default();
        let before = clock.now_ms();
        futures::executor::block_on(clock.sleep(1_500));
        assert_eq!(clock.now_ms(), before + 1_500);
        clock.clone().advance(500);
        assert_eq!(clock.now_ms(), before + 2_000);
    }

    #[test]
    fn the_fake_clock_names_days_in_utc() {
        let clock = FakeClock::default();
        for (ms, day) in [
            (0, "1970-01-01"),
            (-1, "1969-12-31"),
            (86_399_999, "1970-01-01"),
            (951_782_400_000, "2000-02-29"),
            (951_868_800_000, "2000-03-01"),
            (1_798_761_600_000, "2027-01-01"),
            (4_107_542_400_000, "2100-03-01"),
        ] {
            assert_eq!(clock.day(ms), day);
        }
    }
}
