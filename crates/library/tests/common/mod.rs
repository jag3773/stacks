//! Doubles of the library's doors to the outside, for its tests: a vault in memory, a network that
//! answers what the test says, a clock that stands still.
//!
//! ```ignore
//! mod common;
//! use common::*;
//!
//! let vault = MemoryVault::with(&[("References/smith2020.md", "---\ntitle: T\n---\n")]);
//! let http = FakeHttp::new(|req| Reply::json(&format!("{{\"asked\": \"{}\"}}", req.url)));
//! let clock = FixedClock::at(2026, 1, 31);
//! let result = run(lookup(&id, &http, &settings));
//! ```

#![allow(dead_code, unused_imports)] // each test file uses its own part

mod http;
mod vault;

use std::sync::atomic::{AtomicU64, Ordering};

pub use http::{Call, FakeHttp, Reply};
use library::traits::{Clock, Date};
use logic::path::VaultPath;
pub use vault::{MemoryVault, Op};

/// A path of the vault, for a test that knows it is one.
pub fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

/// Waits for async work: the library brings no runtime of its own.
pub fn run<F: Future>(work: F) -> F::Output {
    futures::executor::block_on(work)
}

/// A clock that stands still until `advance`.
pub struct FixedClock {
    today: Date,
    now_ms: AtomicU64,
}

impl FixedClock {
    /// Midnight (UTC) of a day.
    pub fn at(year: i32, month: u8, day: u8) -> FixedClock {
        let days = logic::dates::day_number((year, month.into(), day.into())) - logic::dates::day_number((1970, 1, 1));
        FixedClock { today: Date { year, month, day }, now_ms: AtomicU64::new(days as u64 * 86_400_000) }
    }

    /// Moves the time, not the day.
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
