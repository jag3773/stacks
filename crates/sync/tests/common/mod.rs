//! Devices that share one bucket in memory. Each has its own folder, memory, keys and power.

#![allow(dead_code)] // each test file uses a part of it

use std::sync::Arc;

use futures::executor::block_on;
use logic::{path::VaultPath, sync::filter::Rules};
use sync::{
    Secrets, SyncError,
    bucket::{retry::Patient, s3::Place},
    doors::KeyStore,
    engine::{Ask, Doors, Engine, Report, begin},
    pairing::{Invitation, Joining},
    testing::{FakeClock, MemoryBucket, MemoryFolder, MemoryKeys, MemoryState, Power, SeededChance},
};

/// 2027-01-01 at noon.
pub const NOON: i64 = 1_798_804_800_000;

#[derive(Clone)]
pub struct Device {
    pub folder: MemoryFolder,
    pub state: MemoryState,
    pub keys: MemoryKeys,
    pub bucket: MemoryBucket,
    pub clock: FakeClock,
    pub power: Power,
    pub chance: SeededChance,
    pub rules: Vec<String>,
}

pub fn path(p: &str) -> VaultPath {
    VaultPath::new(p).unwrap()
}

pub fn place() -> Place {
    Place { endpoint: "https://bucket.example".into(), bucket: "notes".into(), region: "auto".into() }
}

impl Device {
    fn off(bucket: &MemoryBucket, clock: &FakeClock, seed: u64) -> Device {
        let power = Power::new();
        Device {
            folder: MemoryFolder::new().with_power(&power).with_clock(Arc::new(clock.clone())),
            state: MemoryState::new().with_power(&power),
            keys: MemoryKeys::new().with_power(&power),
            bucket: bucket.another().with_power(&power),
            clock: clock.clone(),
            power,
            chance: SeededChance::new(seed),
            rules: Rules::defaults(),
        }
    }

    pub fn first(bucket: &MemoryBucket) -> Device {
        let device = Device::off(bucket, &FakeClock::new(NOON), 1);
        block_on(begin(&device.doors(), "desk", "access", "secret")).unwrap();
        device
    }

    /// Joins the vault of `host`, as a user would.
    pub fn join(host: &Device, name: &str, seed: u64) -> Device {
        let device = Device::off(&host.bucket, &host.clock, seed);
        let mut engine = host.engine();
        let made = engine.invite(place(), None).unwrap();
        let invitation = Invitation::parse(&made.to_text().unwrap(), &device.clock).unwrap();
        block_on(async {
            let joining = Joining::ask(invitation, name, &device.bucket, &device.chance).await.unwrap();
            assert_eq!(joining.number(&device.bucket, &device.clock).await, Ok(None));
            let guest = engine.asked(&made).await.unwrap().unwrap();
            assert_eq!(Ok(Some(guest.number.clone())), joining.number(&device.bucket, &device.clock).await);
            engine.admit(&made, &guest).await.unwrap();
            let secrets = joining.granted(&device.bucket, &device.clock).await.unwrap().unwrap();
            device.keys.keep(&secrets).unwrap();
        });
        device
    }

    /// On a disk that takes `a` and `A` for one letter, as those of a Mac and of Windows do.
    pub fn with_one_case(self) -> Device {
        let clock = Arc::new(self.clock.clone());
        Device { folder: MemoryFolder::new().with_power(&self.power).with_clock(clock).with_one_case(), ..self }
    }

    pub fn doors(&self) -> Doors {
        let clock: Arc<dyn sync::doors::Clock> = Arc::new(self.clock.clone());
        Doors {
            folder: Arc::new(self.folder.clone()),
            bucket: Arc::new(Patient::new(self.bucket.clone(), clock.clone())),
            keys: Arc::new(self.keys.clone()),
            clock,
            chance: Arc::new(self.chance.clone()),
        }
    }

    pub fn secrets(&self) -> Secrets {
        self.keys.kept().unwrap()
    }

    /// The program, started again.
    pub fn engine(&self) -> Engine {
        self.try_engine().unwrap()
    }

    pub fn try_engine(&self) -> Result<Engine, SyncError> {
        let rules = Rules::parse(&self.rules).unwrap();
        Engine::open(self.doors(), Box::new(self.state.clone()), self.secrets(), rules)
    }

    pub fn try_pass(&self) -> Result<Report, SyncError> {
        self.clock.advance(10_000);
        block_on(self.try_engine()?.pass(&Ask::everything()))
    }

    pub fn pass(&self) -> Report {
        let report = self.try_pass().unwrap();
        assert_eq!(report.problems, [], "{:?}", self.folder.names());
        report
    }

    pub fn write(&self, p: &str, text: &str) {
        self.folder.write(p, text);
    }
}

/// Every device syncs until none has anything to do; then all folders are the same.
pub fn converge(devices: &[&Device]) {
    for _ in 0..10 {
        let quiet = devices.iter().map(|d| d.pass()).filter(|r| *r == Report::default()).count();
        if quiet == devices.len() {
            for other in &devices[1..] {
                assert_eq!(devices[0].folder.files(), other.folder.files());
            }
            return;
        }
    }
    panic!("the devices never agree");
}

pub fn two() -> (Device, Device) {
    let desk = Device::first(&MemoryBucket::new());
    let lap = Device::join(&desk, "lap", 2);
    (desk, lap)
}
