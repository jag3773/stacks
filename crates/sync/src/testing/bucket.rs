use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use futures::future::{self, BoxFuture};

use super::power::{CUT, Power};
use crate::{
    doors::{Bucket, Created},
    error::BucketError,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    Before(BucketError),
    After(BucketError),
    Stop,
    StopAfter,
}

type Objects = Arc<Mutex<BTreeMap<String, Arc<[u8]>>>>;

#[derive(Clone, Default)]
pub struct MemoryBucket {
    objects: Objects,
    way: Arc<Mutex<Way>>,
    power: Power,
}

#[derive(Default)]
struct Way {
    calls: Vec<String>,
    faults: BTreeMap<usize, Fault>,
    meanwhile: BTreeMap<usize, Box<dyn FnOnce() + Send>>,
}

impl MemoryBucket {
    pub fn new() -> MemoryBucket {
        MemoryBucket::default()
    }

    pub fn another(&self) -> MemoryBucket {
        MemoryBucket { objects: self.objects.clone(), ..MemoryBucket::default() }
    }

    pub fn with_power(self, power: &Power) -> MemoryBucket {
        MemoryBucket { power: power.clone(), ..self }
    }

    pub fn power(&self) -> &Power {
        &self.power
    }

    pub fn fault(&self, call: usize, fault: Fault) {
        self.way().faults.insert(call, fault);
    }

    pub fn meanwhile(&self, call: usize, what: impl FnOnce() + Send + 'static) {
        self.way().meanwhile.insert(call, Box::new(what));
    }

    pub fn mend(&self) {
        let mut way = self.way();
        way.faults.clear();
        way.meanwhile.clear();
    }

    pub fn calls(&self) -> usize {
        self.way().calls.len()
    }

    pub fn told(&self) -> Vec<String> {
        self.way().calls.clone()
    }

    pub fn keys(&self) -> Vec<String> {
        self.objects().keys().cloned().collect()
    }

    pub fn object(&self, key: &str) -> Option<Vec<u8>> {
        self.objects().get(key).map(|bytes| bytes.to_vec())
    }

    pub fn put(&self, key: &str, bytes: &[u8]) {
        self.objects().insert(key.to_string(), bytes.into());
    }

    pub fn remove(&self, key: &str) -> bool {
        self.objects().remove(key).is_some()
    }

    pub fn copy(&self) -> BTreeMap<String, Arc<[u8]>> {
        self.objects().clone()
    }

    pub fn put_back(&self, copy: BTreeMap<String, Arc<[u8]>>) {
        *self.objects() = copy;
    }

    fn objects(&self) -> MutexGuard<'_, BTreeMap<String, Arc<[u8]>>> {
        self.objects.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn way(&self) -> MutexGuard<'_, Way> {
        self.way.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn call<'a, T: Send + 'a>(
        &'a self,
        name: String,
        step: impl FnOnce(&mut BTreeMap<String, Arc<[u8]>>) -> Result<T, BucketError> + Send + 'a,
    ) -> BoxFuture<'a, Result<T, BucketError>> {
        Box::pin(future::lazy(move |_| {
            let (fault, meanwhile) = {
                let mut way = self.way();
                way.calls.push(name);
                let call = way.calls.len();
                (way.faults.remove(&call), way.meanwhile.remove(&call))
            };
            if let Some(what) = meanwhile {
                std::thread::spawn(what).join().expect("what happened meanwhile");
            }
            let cut = || BucketError::Other(CUT.to_string());
            match &fault {
                Some(Fault::Before(error)) if self.power.is_on() => return Err(error.clone()),
                Some(Fault::Stop) => self.power.cut(),
                _ => {}
            }
            let mut objects = self.objects();
            if !self.power.is_on() {
                return Err(cut());
            }
            let before = objects.len();
            let done = step(&mut objects);
            if objects.len() != before {
                self.power.spend();
            }
            match fault {
                Some(Fault::After(error)) => Err(error),
                Some(Fault::StopAfter) => {
                    self.power.cut();
                    Err(cut())
                }
                _ => done,
            }
        }))
    }
}

impl Bucket for MemoryBucket {
    fn create<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> BoxFuture<'a, Result<Created, BucketError>> {
        self.call(format!("create {key}"), move |objects| {
            if objects.contains_key(key) {
                return Ok(Created::Taken);
            }
            objects.insert(key.to_string(), bytes.into());
            Ok(Created::New)
        })
    }

    fn read<'a>(
        &'a self,
        key: &'a str,
        part: Option<(u64, u64)>,
        max: u64,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, BucketError>> {
        self.call(format!("read {key}"), move |objects| {
            if part.is_some_and(|(_, len)| len > max) {
                return Err(BucketError::TooLarge);
            }
            let Some(object) = objects.get(key) else { return Ok(None) };
            let size = object.len() as u64;
            let (from, to) = part.map_or((0, size), |(at, len)| (at.min(size), at.saturating_add(len).min(size)));
            if to - from > max {
                return Err(BucketError::TooLarge);
            }
            Ok(Some(object[from as usize..to as usize].to_vec()))
        })
    }

    fn list<'a>(&'a self, prefix: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<String>, BucketError>> {
        self.call(format!("list {prefix}"), move |objects| {
            let from = objects.range(prefix.to_string()..).map(|(key, _)| key);
            Ok(from.take_while(|key| key.starts_with(prefix)).take(max).cloned().collect())
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), BucketError>> {
        self.call(format!("delete {key}"), move |objects| {
            objects.remove(key);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests;
