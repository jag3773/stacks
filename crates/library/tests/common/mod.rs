#![allow(dead_code, unused_imports)]

mod http;
mod vault;

use std::sync::atomic::{AtomicU64, Ordering};

pub use http::{Call, FakeHttp, Reply};
use library::traits::{Clock, Date};
use logic::path::VaultPath;
pub use vault::{MemoryVault, Op};

pub fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

pub fn run<F: Future>(work: F) -> F::Output {
    futures::executor::block_on(work)
}

pub struct FixedClock {
    today: Date,
    now_ms: AtomicU64,
}

impl FixedClock {
    pub fn at(year: i32, month: u8, day: u8) -> FixedClock {
        let days = logic::dates::day_number((year, month.into(), day.into())) - logic::dates::day_number((1970, 1, 1));
        FixedClock { today: Date { year, month, day }, now_ms: AtomicU64::new(days as u64 * 86_400_000) }
    }

    pub fn advance(&self, ms: u64) {
        self.now_ms.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FixedClock {
    fn today(&self) -> Date {
        self.today
    }

    fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::SeqCst)
    }
}
