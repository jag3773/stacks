//! Patience: what fails for now is tried again, a little later each time, and a write whose answer was lost is settled
//! by looking at what the bucket holds.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use futures::future::BoxFuture;

use crate::{
    doors::{Bucket, Clock, Created},
    error::BucketError,
};

/// The wait before each new try, in milliseconds: six tries over half a minute. The caller goes on later after that.
const WAITS: [u64; 5] = [500, 1_000, 3_000, 8_000, 20_000];
/// How long a wait goes on after it is told to stop.
const SLICE: u64 = 500;

pub struct Patient<B> {
    bucket: B,
    clock: Arc<dyn Clock>,
    stop: Arc<AtomicBool>,
}

impl<B: Bucket> Patient<B> {
    pub fn new(bucket: B, clock: Arc<dyn Clock>) -> Patient<B> {
        Patient { bucket, clock, stop: Arc::default() }
    }

    /// Once `stop` is true nothing is tried again: the engine's own (`Engine::stop_with`), most often.
    pub fn stopped_by(self, stop: Arc<AtomicBool>) -> Patient<B> {
        Patient { stop, ..self }
    }

    pub fn inner(&self) -> &B {
        &self.bucket
    }

    /// Tries `step` until it is done, fails for good, or was tried enough.
    async fn insist<'a, T>(
        &'a self,
        step: impl Fn() -> BoxFuture<'a, Result<T, BucketError>>,
    ) -> Result<T, BucketError> {
        for wait in WAITS {
            match step().await {
                Err(e) if e.passes() => {
                    let mut left = wait;
                    while left > 0 {
                        if self.stop.load(Ordering::Relaxed) {
                            return Err(e);
                        }
                        self.clock.sleep(left.min(SLICE)).await;
                        left = left.saturating_sub(SLICE);
                    }
                }
                done => return done,
            }
        }
        step().await
    }

    /// The object at `key` is the one just written. Two devices never write the same bytes: each seals with its own
    /// chance.
    async fn is_ours(&self, key: &str, bytes: &[u8]) -> Result<Option<bool>, BucketError> {
        match self.read(key, None, bytes.len() as u64).await {
            Ok(there) => Ok(there.map(|there| there == bytes)),
            Err(BucketError::TooLarge) => Ok(Some(false)),
            Err(e) => Err(e),
        }
    }
}

impl<B: Bucket> Bucket for Patient<B> {
    /// `New` also if an earlier try wrote it. The client or a server on the way may have tried twice without a word, so
    /// each `Taken` is looked at, not only one after a failure.
    fn create<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> BoxFuture<'a, Result<Created, BucketError>> {
        Box::pin(async move {
            // Twice: an object may be deleted between the refusal and the look at it.
            for _ in 0..2 {
                if self.insist(|| self.bucket.create(key, bytes.clone())).await? == Created::New {
                    return Ok(Created::New);
                }
                match self.is_ours(key, &bytes).await? {
                    Some(true) => return Ok(Created::New),
                    Some(false) => return Ok(Created::Taken),
                    None => {}
                }
            }
            Err(BucketError::Busy(format!("{key}: taken, then not there")))
        })
    }

    fn read<'a>(
        &'a self,
        key: &'a str,
        part: Option<(u64, u64)>,
        max: u64,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, BucketError>> {
        Box::pin(self.insist(move || self.bucket.read(key, part, max)))
    }

    fn list<'a>(&'a self, prefix: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<String>, BucketError>> {
        Box::pin(self.insist(move || self.bucket.list(prefix, max)))
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), BucketError>> {
        Box::pin(self.insist(move || self.bucket.delete(key)))
    }
}

/// A bucket can be lent, shared, and chosen at run time.
macro_rules! through {
    ($($pointer:ty),*) => {$(
        impl<B: Bucket + ?Sized> Bucket for $pointer {
            fn create<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> BoxFuture<'a, Result<Created, BucketError>> {
                (**self).create(key, bytes)
            }

            fn read<'a>(
                &'a self,
                key: &'a str,
                part: Option<(u64, u64)>,
                max: u64,
            ) -> BoxFuture<'a, Result<Option<Vec<u8>>, BucketError>> {
                (**self).read(key, part, max)
            }

            fn list<'a>(&'a self, prefix: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<String>, BucketError>> {
                (**self).list(prefix, max)
            }

            fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), BucketError>> {
                (**self).delete(key)
            }
        }
    )*};
}

through!(&B, Arc<B>);

#[cfg(test)]
mod tests {
    use futures::executor::block_on;

    use super::*;
    use crate::testing::{FakeClock, Fault, MemoryBucket};

    fn patient() -> (Patient<MemoryBucket>, FakeClock) {
        let clock = FakeClock::default();
        (Patient::new(MemoryBucket::new(), Arc::new(clock.clone())), clock)
    }

    fn later() -> BucketError {
        BucketError::Busy("later".into())
    }

    #[test]
    fn what_fails_for_now_is_tried_again_after_growing_waits() {
        let (bucket, clock) = patient();
        for call in 1..=3 {
            bucket.inner().fault(call, Fault::Before(BucketError::Timeout));
        }
        let start = clock.now_ms();
        assert_eq!(block_on(bucket.create("a", b"1".to_vec())), Ok(Created::New));
        assert_eq!(clock.now_ms() - start, 500 + 1_000 + 3_000);
        assert_eq!(bucket.inner().calls(), 4);
    }

    #[test]
    fn patience_has_an_end_and_what_fails_for_good_is_tried_once() {
        let (bucket, _) = patient();
        for call in 1..=20 {
            bucket.inner().fault(call, Fault::Before(later()));
        }
        assert_eq!(block_on(bucket.read("a", None, 10)), Err(later()));
        assert_eq!(bucket.inner().calls(), WAITS.len() + 1);

        for error in [BucketError::Clock, BucketError::NoBucket, BucketError::Refused("no".into())] {
            let (bucket, clock) = patient();
            let start = clock.now_ms();
            bucket.inner().fault(1, Fault::Before(error.clone()));
            assert_eq!(block_on(bucket.list("a", 10)), Err(error));
            assert_eq!((bucket.inner().calls(), clock.now_ms()), (1, start));
        }
    }

    #[test]
    fn a_write_whose_answer_was_lost_is_known_as_ours() {
        let (bucket, _) = patient();
        bucket.inner().fault(1, Fault::After(BucketError::Timeout));
        assert_eq!(block_on(bucket.create("log/1", b"ours".to_vec())), Ok(Created::New));
        assert_eq!(bucket.inner().calls(), 3, "the write, its second try, and a look");
    }

    #[test]
    fn a_name_another_device_took_while_the_answer_was_lost_is_theirs() {
        for theirs in [&b"them"[..], b"someone else's, and longer", b""] {
            let (bucket, _) = patient();
            bucket.inner().fault(1, Fault::Before(BucketError::Timeout));
            bucket.inner().put("log/1", theirs);
            assert_eq!(block_on(bucket.create("log/1", b"ours".to_vec())), Ok(Created::Taken));
            assert_eq!(bucket.inner().object("log/1").as_deref(), Some(theirs));
        }
    }

    #[test]
    fn a_write_that_cannot_be_settled_is_an_error_and_not_a_guess() {
        let (bucket, _) = patient();
        bucket.inner().fault(1, Fault::After(BucketError::Timeout));
        for call in 3..=20 {
            bucket.inner().fault(call, Fault::Before(later()));
        }
        assert_eq!(block_on(bucket.create("log/1", b"ours".to_vec())), Err(later()));
    }

    #[test]
    fn a_wait_ends_soon_once_told_to_stop() {
        let (bucket, clock) = patient();
        let stop = Arc::new(AtomicBool::new(false));
        let bucket = bucket.stopped_by(stop.clone());
        for call in 1..=20 {
            bucket.inner().fault(call, Fault::Before(later()));
        }
        bucket.inner().meanwhile(4, move || stop.store(true, Ordering::Relaxed));
        let start = clock.now_ms();
        assert_eq!(block_on(bucket.read("a", None, 10)), Err(later()));
        assert_eq!((bucket.inner().calls(), clock.now_ms() - start), (4, 4_500));
    }

    #[test]
    fn a_kill_is_not_waited_out() {
        let (bucket, clock) = patient();
        let start = clock.now_ms();
        bucket.inner().power().cut();
        assert!(block_on(bucket.delete("a")).is_err());
        assert_eq!((bucket.inner().calls(), clock.now_ms()), (1, start));
    }
}
