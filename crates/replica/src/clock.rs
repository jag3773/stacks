//! The computer's clock and chance, for the engine.

use std::{
    io, thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use futures::{FutureExt, channel::oneshot, future::BoxFuture};
use sync::doors::{Chance, Clock};

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        // A clock before 1970 is wrong either way: the bucket will say so.
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
    }

    fn day(&self, at_ms: i64) -> String {
        let (year, month, day, _, _) = platform::clock::local_at(at_ms.div_euclid(1000));
        logic::lang::date_name((year, month, day))
    }

    // ponytail: a thread for each wait. The engine has one at a time, and a few retries.
    fn sleep(&self, ms: u64) -> BoxFuture<'_, ()> {
        let (wake, woken) = oneshot::channel::<()>();
        let wait = Duration::from_millis(ms);
        let started = thread::Builder::new().spawn(move || {
            thread::sleep(wait);
            wake.send(()).ok();
        });
        async move {
            match started {
                Ok(_) => drop(woken.await),
                // Without a thread, this one waits: no wait at all would ask the server again and again.
                Err(_) => thread::sleep(wait),
            }
        }
        .boxed()
    }
}

/// The operating system's.
pub struct SystemChance;

impl Chance for SystemChance {
    fn fill(&self, bytes: &mut [u8]) -> io::Result<()> {
        getrandom::fill(bytes).map_err(|e| io::Error::other(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use futures::executor::block_on;

    use super::*;

    #[test]
    fn today_is_the_day_of_now() {
        let before = platform::clock::today();
        let day = SystemClock.day(SystemClock.now_ms());
        // Midnight may fall between two looks.
        let days = [before, platform::clock::today()].map(logic::lang::date_name);
        assert!(days.contains(&day), "{day}");
        // Half a second before 1970 is not in the first day for a time zone at or behind Greenwich.
        assert_eq!(SystemClock.day(-500), SystemClock.day(-1000));
    }

    #[test]
    fn a_wait_lasts_as_long_as_asked() {
        let start = Instant::now();
        block_on(SystemClock.sleep(30));
        assert!(start.elapsed() >= Duration::from_millis(30));
    }

    #[test]
    fn chance_is_never_twice_the_same() {
        let mut drawn = [[0; 32]; 2];
        for bytes in &mut drawn {
            SystemChance.fill(bytes).unwrap();
        }
        assert!(drawn[0] != drawn[1] && drawn[0] != [0; 32]);
    }
}
