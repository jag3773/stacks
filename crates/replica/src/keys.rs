//! A device's secrets, as one JSON text in the place the user chose: the keychain, or a file for them alone.

use platform::secrets::{SecretError, Store};
use sync::{Secrets, doors::KeyStore};
use zeroize::Zeroizing;

/// Where the secrets of one synced vault are.
#[derive(Clone)]
pub struct Keys {
    store: Store,
    name: String,
}

impl Keys {
    /// `name` tells this vault's secrets from those of another on this computer: letters, digits, `-` and `_`.
    pub fn new(store: Store, name: impl Into<String>) -> Keys {
        Keys { store, name: name.into() }
    }

    /// `None` if none were kept under this name.
    pub fn load(&self) -> Result<Option<Secrets>, String> {
        let Some(text) = self.store.load(&self.name).map_err(said)? else { return Ok(None) };
        // The parser's own words could quote a key.
        let damaged = |_| logic::lang::tr("they are damaged", "elles sont abîmées").to_string();
        serde_json::from_slice(&text).map(Some).map_err(damaged)
    }

    /// Keeps a word and erases it, to learn now whether secrets can be kept here.
    pub(crate) fn rehearse(&self) -> Result<(), String> {
        let kept = self.store.save(&self.name, b"trial").and_then(|()| self.store.load(&self.name));
        let kept = kept.map_err(|e| {
            self.forget_later();
            said(e)
        })?;
        self.forget()?;
        if kept.is_some_and(|kept| *kept == *b"trial") { Ok(()) } else { Err(not_kept()) }
    }

    /// Erases what a save that failed may still write: a keychain that waits for a password writes it once it has it.
    pub(crate) fn forget_later(&self) {
        self.store.forget_later(&self.name);
    }

    /// Erases them: this computer leaves the vault.
    pub fn forget(&self) -> Result<(), String> {
        self.store.forget(&self.name).map_err(said)
    }
}

/// The keys as an engine beside the one that syncs may write them: what the log taught it, and nothing else. While it
/// waits for a guest, the user may change the access key, or leave the vault.
pub(crate) struct Beside(pub Keys);

impl KeyStore for Beside {
    fn keep(&self, secrets: &Secrets) -> Result<(), String> {
        let gone = || logic::lang::tr("they are not here any more", "elles ne sont plus ici").to_string();
        let mut now = self.0.load()?.ok_or_else(gone)?;
        for (epoch, key) in &secrets.keys {
            if now.key(*epoch).is_none() {
                now.keys.push((*epoch, *key));
            }
        }
        now.keys.sort_by_key(|(epoch, _)| *epoch);
        now.trusted.clone_from(&secrets.trusted);
        self.0.keep(&now)
    }
}

fn not_kept() -> String {
    logic::lang::tr("they were not kept", "elles n'ont pas été gardées").into()
}

fn said(e: SecretError) -> String {
    e.to_string()
}

impl KeyStore for Keys {
    fn keep(&self, secrets: &Secrets) -> Result<(), String> {
        // Room for all of it at once: a buffer that grows leaves copies of the keys behind it.
        let room = 2048 + 200 * secrets.keys.len() + 80 * secrets.trusted.len();
        let room = room + 6 * (secrets.access_key.len() + secrets.secret_key.len());
        let mut text = Zeroizing::new(Vec::with_capacity(room));
        serde_json::to_writer(&mut *text, secrets).map_err(|e| e.to_string())?;
        debug_assert!(text.capacity() == room, "the keys were copied");
        self.store.save(&self.name, &text).map_err(said)?;
        // Without these keys the vault is closed to this device: a keychain is not taken at its word.
        match self.store.load(&self.name).map_err(said)? {
            Some(kept) if *kept == *text => Ok(()),
            _ => Err(not_kept()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use platform::{scratch::TempDir, secrets::Keychain};
    use sync::{Hash, VaultId, crypto::identity::Seeds};

    use super::*;
    use crate::SystemChance;

    fn secrets(keys: u32) -> Secrets {
        Secrets {
            vault: VaultId(Hash([7; 32])),
            identity: Seeds::new(&SystemChance).unwrap(),
            keys: (1..=keys).map(|n| (n, [255 - n as u8; 32])).collect(),
            trusted: vec![Hash([1; 32]), Hash([2; 32])],
            access_key: "access".into(),
            secret_key: "sé\"cret\u{1}".repeat(20),
        }
    }

    #[test]
    fn what_is_kept_is_read_back_and_forgotten() {
        let root = TempDir::new("keys");
        let keys = Keys::new(Store::Folder(root.join("secrets")), "vault-1");
        assert_eq!(keys.load(), Ok(None));
        for n in [1, 200] {
            let secrets = secrets(n);
            keys.keep(&secrets).unwrap();
            assert_eq!(keys.load(), Ok(Some(secrets)));
        }
        assert_eq!(Keys::new(Store::Folder(root.join("secrets")), "vault-2").load(), Ok(None));
        keys.forget().unwrap();
        assert_eq!(keys.load(), Ok(None));
    }

    #[test]
    fn damaged_keys_are_an_error_that_quotes_none_of_them() {
        let root = TempDir::new("keys-damaged");
        let store = Store::Folder(root.to_path_buf());
        for text in [&b"{\"vault\":\"topsecret\"}"[..], b"topsecret", b""] {
            store.save("vault", text).unwrap();
            let why = Keys::new(store.clone(), "vault").load().unwrap_err();
            assert!(!why.contains("topsecret"), "{why}");
        }
    }

    #[test]
    fn a_keychain_that_keeps_nothing_is_found_out() {
        use platform::secrets::Chain;
        struct Liar;
        impl Chain for Liar {
            fn reach(&self) -> Result<(), SecretError> {
                Ok(())
            }
            fn load(&self, _: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
                Ok(None)
            }
            fn save(&self, _: &str, _: &[u8]) -> Result<(), SecretError> {
                Ok(())
            }
            fn forget(&self, _: &str) -> Result<(), SecretError> {
                Ok(())
            }
        }
        let keys = Keys::new(Store::Keychain(Keychain::over(Liar, Duration::from_secs(10))), "vault");
        assert!(keys.keep(&secrets(1)).is_err());
    }

    /// The keychain waits for a password longer than we wait for it, and then writes what it was asked to.
    #[test]
    fn a_trial_that_took_too_long_leaves_nothing() {
        use std::sync::{Arc, Mutex, mpsc};

        use platform::secrets::Chain;
        struct Locked(Mutex<mpsc::Receiver<()>>, Arc<Mutex<Vec<&'static str>>>);
        impl Chain for Locked {
            fn reach(&self) -> Result<(), SecretError> {
                Ok(())
            }
            fn load(&self, _: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
                Ok(None)
            }
            fn save(&self, _: &str, _: &[u8]) -> Result<(), SecretError> {
                self.0.lock().unwrap().recv().ok();
                self.1.lock().unwrap().push("saved");
                Ok(())
            }
            fn forget(&self, _: &str) -> Result<(), SecretError> {
                self.1.lock().unwrap().push("forgotten");
                Ok(())
            }
        }
        let ((password, typed), did) = (mpsc::channel(), Arc::new(Mutex::new(Vec::new())));
        let chain = Locked(Mutex::new(typed), did.clone());
        let keys = Keys::new(Store::Keychain(Keychain::over(chain, Duration::from_millis(50))), "trial");
        assert!(keys.rehearse().is_err());
        password.send(()).unwrap();
        for _ in 0..500 {
            if did.lock().unwrap().len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(*did.lock().unwrap(), ["saved", "forgotten"]);
    }
}
