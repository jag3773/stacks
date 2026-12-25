//! The computer's clock.

use std::time::{SystemTime, UNIX_EPOCH};

use library::traits::{Clock, Date};

pub struct LocalClock;

impl Clock for LocalClock {
    fn today(&self) -> Date {
        let (year, month, day) = platform::clock::today();
        Date { year, month: month as u8, day: day as u8 }
    }

    fn now_ms(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
    }
}
