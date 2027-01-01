//! The system's keychain: the Keychain of macOS, the Secret Service of a Linux desktop. Its calls have no time limit
//! of their own, so one thread makes them all, in order, and who asks waits only so long.
//!
//! The crates behind it are those `keyring` is made of. That one picks a store once for the whole program and keeps its
//! first failure for ever; here each call opens the keychain again, since a program that runs for days may outlive the
//! keychain's own.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, LazyLock,
        atomic::{AtomicU8, Ordering::SeqCst},
        mpsc::{self, RecvTimeoutError, SyncSender, TrySendError, sync_channel},
    },
    thread,
    time::Duration,
};

use logic::lang::tr;
use zeroize::Zeroizing;

use super::SecretError;

/// The name all our entries share.
#[cfg_attr(any(test, feature = "testing"), allow(dead_code))]
const SERVICE: &str = "stacks";
/// Calls that wait for the one under way. Each may hold a secret.
const WAITING: usize = 16;
/// To know if there is a keychain at all.
const QUICK: Duration = Duration::from_secs(5);

/// What a keychain does, for as long as it takes.
pub trait Chain: Send + Sync {
    /// Whether it is there, locked or not.
    fn reach(&self) -> Result<(), SecretError>;
    fn load(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError>;
    fn save(&self, name: &str, secret: &[u8]) -> Result<(), SecretError>;
    fn forget(&self, name: &str) -> Result<(), SecretError>;
}

type Job = Box<dyn FnOnce(&dyn Chain) + Send>;

/// A keychain, and how long to wait for it.
#[derive(Clone)]
pub struct Keychain {
    jobs: SyncSender<Job>,
    patience: Duration,
}

/// Whether this computer has a keychain that answers, locked or not.
pub fn available() -> bool {
    Keychain::system(QUICK).call(|chain| chain.reach()).is_ok()
}

impl Keychain {
    /// The system's. In the tests there is none, whatever the computer has.
    pub(super) fn system(patience: Duration) -> Keychain {
        static JOBS: LazyLock<SyncSender<Job>> = LazyLock::new(|| {
            #[cfg(any(test, feature = "testing"))]
            return work(Box::new(Nowhere));
            #[cfg(not(any(test, feature = "testing")))]
            work(Box::new(System))
        });
        Keychain { jobs: JOBS.clone(), patience }
    }

    /// A keychain of the tests' own.
    #[cfg(any(test, feature = "testing"))]
    pub fn over(chain: impl Chain + 'static, patience: Duration) -> Keychain {
        Keychain { jobs: work(Box::new(chain)), patience }
    }

    pub(super) fn load(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
        let name = name.to_string();
        self.call(move |chain| chain.load(&name))
    }

    pub(super) fn save(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        let (name, secret) = (name.to_string(), Zeroizing::new(secret.to_vec()));
        self.call(move |chain| chain.save(&name, &secret))
    }

    pub(super) fn forget(&self, name: &str) -> Result<(), SecretError> {
        let name = name.to_string();
        self.call(move |chain| chain.forget(&name))
    }

    pub(super) fn forget_later(&self, name: &str) {
        let name = name.to_string();
        self.jobs.try_send(Box::new(move |chain| drop(chain.forget(&name)))).ok();
    }

    fn call<T: Send + 'static>(
        &self,
        ask: impl FnOnce(&dyn Chain) -> Result<T, SecretError> + Send + 'static,
    ) -> Result<T, SecretError> {
        const WAITS: u8 = 0;
        const BEGUN: u8 = 1;
        const LEFT: u8 = 2;
        let (done, answer) = mpsc::channel();
        let state = Arc::new(AtomicU8::new(WAITS));
        let theirs = state.clone();
        let job: Job = Box::new(move |chain| {
            // Nobody waits any more: an old secret must not be written after a newer one.
            if theirs.compare_exchange(WAITS, BEGUN, SeqCst, SeqCst).is_ok() {
                done.send(ask(chain)).ok();
            }
        });
        self.jobs.try_send(job).map_err(|e| match e {
            TrySendError::Full(_) => SecretError::TimedOut,
            TrySendError::Disconnected(_) => stopped(),
        })?;
        answer.recv_timeout(self.patience).unwrap_or_else(|e| match e {
            RecvTimeoutError::Timeout => {
                state.compare_exchange(WAITS, LEFT, SeqCst, SeqCst).ok();
                Err(SecretError::TimedOut)
            }
            RecvTimeoutError::Disconnected => Err(stopped()),
        })
    }
}

fn stopped() -> SecretError {
    SecretError::Other(tr("the keychain failed", "le trousseau a échoué").into())
}

/// The thread that makes the calls, for as long as a `Keychain` leads to it.
fn work(chain: Box<dyn Chain>) -> SyncSender<Job> {
    let (jobs, next) = sync_channel::<Job>(WAITING);
    let work = move || {
        for job in next {
            // A panic in the client of the keychain ends that call alone.
            catch_unwind(AssertUnwindSafe(|| job(&*chain))).ok();
        }
    };
    // Without a thread, each call says that the keychain failed.
    thread::Builder::new().name("keychain".into()).spawn(work).ok();
    jobs
}

/// No keychain.
#[cfg(any(test, feature = "testing"))]
struct Nowhere;

#[cfg(any(test, feature = "testing"))]
impl Chain for Nowhere {
    fn reach(&self) -> Result<(), SecretError> {
        Err(SecretError::NoKeychain("a test".into()))
    }

    fn load(&self, _: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
        self.reach().map(|()| None)
    }

    fn save(&self, _: &str, _: &[u8]) -> Result<(), SecretError> {
        self.reach()
    }

    fn forget(&self, _: &str) -> Result<(), SecretError> {
        self.reach()
    }
}

/// The real one.
#[cfg_attr(any(test, feature = "testing"), allow(dead_code))]
struct System;

#[cfg_attr(any(test, feature = "testing"), allow(dead_code))]
impl System {
    fn open() -> Result<Arc<keyring_core::CredentialStore>, SecretError> {
        #[cfg(target_os = "linux")]
        let store = zbus_secret_service_keyring_store::Store::new();
        #[cfg(target_os = "macos")]
        let store = apple_native_keyring_store::keychain::Store::new();
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let store: Result<Arc<keyring_core::mock::Store>, _> = Err(keyring_core::Error::NoDefaultStore);
        match store {
            Ok(store) => Ok(store),
            Err(e) => Err(SecretError::NoKeychain(e.to_string())),
        }
    }

    fn entry(name: &str) -> Result<keyring_core::Entry, SecretError> {
        System::open()?.build(SERVICE, name, None).map_err(refused)
    }
}

/// An error is told by its text alone: some carry the bytes that were read.
fn refused(e: keyring_core::Error) -> SecretError {
    SecretError::Other(match e {
        keyring_core::Error::Ambiguous(_) => {
            tr("the keychain has several entries of this name", "le trousseau a plusieurs entrées de ce nom").into()
        }
        e => e.to_string(),
    })
}

impl Chain for System {
    fn reach(&self) -> Result<(), SecretError> {
        System::open().map(|_| ())
    }

    fn load(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
        match System::entry(name)?.get_secret() {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(refused(e)),
        }
    }

    fn save(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        System::entry(name)?.set_secret(secret).map_err(refused)
    }

    fn forget(&self, name: &str) -> Result<(), SecretError> {
        match System::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(refused(e)),
        }
    }
}
