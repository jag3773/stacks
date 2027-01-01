use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

use super::{keychain::Chain, *};
use crate::scratch::TempDir;

const NAME: &str = "vault-1a2b";

/// A keychain in memory, which can be locked.
#[derive(Clone, Default)]
struct Fake {
    held: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    lock: Arc<Mutex<()>>,
}

impl Chain for Fake {
    fn reach(&self) -> Result<(), SecretError> {
        Ok(())
    }

    fn load(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
        let _open = self.lock.lock().unwrap();
        assert_ne!(name, "panic", "asked for by the test");
        Ok(self.held.lock().unwrap().get(name).cloned().map(Zeroizing::new))
    }

    fn save(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        let _open = self.lock.lock().unwrap();
        self.held.lock().unwrap().insert(name.into(), secret.to_vec());
        Ok(())
    }

    fn forget(&self, name: &str) -> Result<(), SecretError> {
        self.held.lock().unwrap().remove(name);
        Ok(())
    }
}

fn text(secret: Option<Zeroizing<Vec<u8>>>) -> Option<String> {
    secret.map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
}

#[test]
fn a_secret_is_kept_replaced_and_forgotten_in_both_places() {
    let root = TempDir::new("secrets");
    let chain = Store::Keychain(Keychain::over(Fake::default(), Duration::from_secs(10)));
    for store in [Store::Folder(root.join("new/secrets")), chain] {
        assert_eq!(store.load(NAME), Ok(None));
        store.forget(NAME).unwrap();
        store.save(NAME, b"one").unwrap();
        store.save(NAME, b"two").unwrap();
        assert_eq!(text(store.load(NAME).unwrap()).as_deref(), Some("two"));
        assert_eq!(store.load("other"), Ok(None));
        store.forget(NAME).unwrap();
        assert_eq!(store.load(NAME), Ok(None));
    }
}

#[test]
fn a_name_that_is_a_path_is_refused() {
    let root = TempDir::new("secret-names");
    let store = Store::Folder(root.join("secrets"));
    for name in ["", ".", "..", "../out", "a/b", ".hidden", "a\\b", "é", "a b", "end.", &"a".repeat(101)] {
        assert_eq!(store.save(name, b"x"), Err(SecretError::BadName), "{name}");
        assert_eq!(store.load(name), Err(SecretError::BadName), "{name}");
    }
}

#[test]
fn a_keychain_that_waits_for_a_password_does_not_hold_the_program() {
    let fake = Fake::default();
    let store = Store::Keychain(Keychain::over(fake.clone(), Duration::from_millis(100)));
    store.save(NAME, b"old").unwrap();
    let locked = fake.lock.lock().unwrap();
    let start = Instant::now();
    assert_eq!(store.load(NAME), Err(SecretError::TimedOut));
    // Those that wait behind it are given up before they begin: none is written later, over a newer one.
    for _ in 0..40 {
        assert_eq!(Store::Keychain(Keychain::clone(chain(&store))).save(NAME, b"late"), Err(SecretError::TimedOut));
    }
    assert!(start.elapsed() < Duration::from_secs(8));
    drop(locked);
    let end = Instant::now() + Duration::from_secs(10);
    let read = loop {
        match store.load(NAME) {
            Err(SecretError::TimedOut) if Instant::now() < end => thread::sleep(Duration::from_millis(10)),
            read => break read,
        }
    };
    assert_eq!(text(read.unwrap()).as_deref(), Some("old"));
}

fn chain(store: &Store) -> &Keychain {
    let Store::Keychain(keychain) = store else { panic!() };
    keychain
}

#[test]
fn a_keychain_that_fails_once_is_asked_again() {
    let store = Store::Keychain(Keychain::over(Fake::default(), Duration::from_secs(10)));
    assert!(matches!(store.load("panic"), Err(SecretError::Other(_))));
    // The fake's lock was poisoned by that panic: another name of the same thread still answers.
    store.forget(NAME).unwrap();
}

/// The caller is told, and nothing is written elsewhere.
#[test]
fn without_a_keychain_nothing_goes_to_a_file() {
    let root = TempDir::new("no-keychain");
    let _guard = config::isolate(&root);
    assert!(!available());
    let store = Store::keychain(Duration::from_secs(10));
    assert!(matches!(store.save(NAME, b"x"), Err(SecretError::NoKeychain(_))));
    assert!(matches!(store.load(NAME), Err(SecretError::NoKeychain(_))));
    assert!(!config::secrets_dir().exists());
    Store::folder().save(NAME, b"x").unwrap();
    assert!(config::secrets_dir().join(NAME).is_file() && config::secrets_dir().starts_with(&*root));
}

#[cfg(unix)]
mod files {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn the_file_and_its_folder_are_for_their_user_alone() {
        let root = TempDir::new("secret-modes");
        let (dir, file) = (root.join("secrets"), root.join("secrets").join(NAME));
        let store = Store::Folder(dir.clone());
        store.save(NAME, b"one").unwrap();
        assert_eq!((mode(&dir), mode(&file)), (0o700, 0o600));
        for wide in [0o640, 0o604, 0o622, 0o644] {
            set_mode(&file, wide);
            assert_eq!(store.load(NAME), Err(SecretError::Exposed(file.clone())), "{wide:o}");
        }
        let said = SecretError::Exposed(file.clone()).to_string();
        assert!(said.contains("vault-1a2b") && said.contains("chmod 600"), "{said}");
        // A new secret does not take the rights of the exposed one.
        set_mode(&dir, 0o755);
        store.save(NAME, b"two").unwrap();
        assert_eq!((mode(&dir), mode(&file)), (0o700, 0o600));
        assert_eq!(text(store.load(NAME).unwrap()).as_deref(), Some("two"));
    }

    #[test]
    fn a_failed_write_leaves_the_old_secret() {
        let root = TempDir::new("secret-failed");
        let store = Store::Folder(root.to_path_buf());
        store.save(NAME, b"old").unwrap();
        atomic::refuse_writes(&root.join(NAME), true);
        assert!(matches!(store.save(NAME, b"new"), Err(SecretError::Other(_))));
        assert_eq!(text(store.load(NAME).unwrap()).as_deref(), Some("old"));
        assert_eq!(store.save(NAME, &vec![0; LARGEST as usize + 1]), Err(SecretError::TooLarge));
        assert_eq!(fs::read_dir(&*root).unwrap().count(), 1, "nothing is left beside it");
    }

    #[test]
    fn a_link_in_our_folder_is_not_followed_out_of_it() {
        let root = TempDir::new("secret-link");
        let (out, store) = (root.join("out"), Store::Folder(root.join("secrets")));
        store.save("other", b"x").unwrap();
        fs::write(&out, "theirs").unwrap();
        symlink(&out, root.join("secrets").join(NAME)).unwrap();
        assert!(matches!(store.save(NAME, b"new"), Err(SecretError::Other(_))));
        assert_eq!(fs::read_to_string(&out).unwrap(), "theirs");
    }

    #[test]
    fn what_a_killed_write_left_is_removed_once_it_is_old() {
        let root = TempDir::new("secret-sweep");
        let store = Store::Folder(root.to_path_buf());
        let (old, fresh) = (root.join(".stacks-1-0.tmp"), root.join(".stacks-1-1.tmp"));
        for file in [&old, &fresh] {
            fs::write(file, "a secret").unwrap();
        }
        let then = SystemTime::now() - 2 * ABANDONED;
        fs::File::options().write(true).open(&old).unwrap().set_modified(then).unwrap();
        store.save(NAME, b"x").unwrap();
        assert!(!old.exists() && fresh.exists());
    }
}
