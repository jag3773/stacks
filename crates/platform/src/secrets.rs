use std::{
    fmt, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use logic::lang::tr;
use zeroize::Zeroizing;

use crate::{atomic, config};

mod keychain;

#[cfg(any(test, feature = "testing"))]
pub use keychain::Chain;
pub use keychain::{Keychain, available};

const LARGEST: u64 = 1 << 20;
const ABANDONED: Duration = Duration::from_secs(3600);

#[derive(Clone)]
pub enum Store {
    Keychain(Keychain),
    Folder(PathBuf),
}

impl Store {
    pub fn keychain(patience: Duration) -> Store {
        Store::Keychain(Keychain::system(patience))
    }

    pub fn folder() -> Store {
        Store::Folder(config::secrets_dir())
    }

    pub fn load(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
        check(name)?;
        match self {
            Store::Keychain(keychain) => keychain.load(name),
            Store::Folder(dir) => read(&dir.join(name)),
        }
    }

    pub fn save(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        check(name)?;
        if secret.len() as u64 > LARGEST {
            return Err(SecretError::TooLarge);
        }
        match self {
            Store::Keychain(keychain) => keychain.save(name, secret),
            Store::Folder(dir) => write(dir, name, secret),
        }
    }

    pub fn forget_later(&self, name: &str) {
        match self {
            Store::Keychain(keychain) => keychain.forget_later(name),
            Store::Folder(_) => drop(self.forget(name)),
        }
    }

    pub fn forget(&self, name: &str) -> Result<(), SecretError> {
        check(name)?;
        match self {
            Store::Keychain(keychain) => keychain.forget(name),
            Store::Folder(dir) => match fs::remove_file(dir.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(SecretError::Other(e.to_string())),
                _ => {
                    atomic::sync_dir(&dir.join(name));
                    Ok(())
                }
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecretError {
    NoKeychain(String),
    TimedOut,
    Exposed(PathBuf),
    TooLarge,
    BadName,
    Other(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            SecretError::NoKeychain(why) => {
                return write!(f, "{}: {why}", tr("no keychain answers", "aucun trousseau ne répond"));
            }
            SecretError::TimedOut => tr(
                "the keychain did not answer in time: it may be locked",
                "le trousseau n'a pas répondu à temps : il est peut-être verrouillé",
            ),
            SecretError::Exposed(file) => {
                let text = tr(
                    "is readable by other users. If none of them had it, make it yours alone (chmod 600)",
                    "est lisible par d'autres utilisateurs. Si aucun ne l'a lu, réservez-le-vous (chmod 600)",
                );
                return write!(f, "{} {text}", file.display());
            }
            SecretError::TooLarge => tr("too large for a secret", "trop gros pour un secret"),
            SecretError::BadName => tr("not a name for a secret", "pas un nom de secret"),
            SecretError::Other(why) => why,
        };
        f.write_str(text)
    }
}

impl std::error::Error for SecretError {}

impl From<io::Error> for SecretError {
    fn from(e: io::Error) -> Self {
        SecretError::Other(e.to_string())
    }
}

fn check(name: &str) -> Result<(), SecretError> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
    let good =
        (1..=100).contains(&name.len()) && name.bytes().all(fine) && !name.starts_with('.') && !name.ends_with('.');
    if good { Ok(()) } else { Err(SecretError::BadName) }
}

fn read(path: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, SecretError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SecretError::Other(format!("{}: {e}", path.display()))),
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(SecretError::Other(format!("{}: {}", path.display(), tr("not a file", "pas un fichier"))));
    }
    if exposed(&meta) {
        return Err(SecretError::Exposed(path.to_path_buf()));
    }
    if meta.len() > LARGEST {
        return Err(SecretError::TooLarge);
    }
    let mut secret = Zeroizing::new(Vec::with_capacity(meta.len() as usize + 1));
    file.take(meta.len()).read_to_end(&mut secret)?;
    Ok(Some(secret))
}

fn exposed(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.mode() & 0o077 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

fn write(dir: &Path, name: &str, secret: &[u8]) -> Result<(), SecretError> {
    make_private(dir)?;
    sweep(dir);
    let path = dir.join(name);
    if path.symlink_metadata().is_ok_and(|meta| !meta.is_file()) {
        return Err(SecretError::Other(format!("{}: {}", path.display(), tr("not a file", "pas un fichier"))));
    }
    let fill = |file: &mut fs::File| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(secret)
    };
    atomic::write_with(&path, fill).map_err(|e| SecretError::Other(format!("{}: {e}", path.display())))
}

fn make_private(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        if fs::metadata(dir)?.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
    #[cfg(not(unix))]
    fs::create_dir_all(dir)
}

fn sweep(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = || {
            let written = entry.metadata().and_then(|meta| meta.modified()).ok()?;
            SystemTime::now().duration_since(written).ok()
        };
        if atomic::staged_by(&entry.file_name().to_string_lossy()).is_some() && old().is_some_and(|age| age > ABANDONED)
        {
            fs::remove_file(entry.path()).ok();
        }
    }
}

#[cfg(test)]
mod tests;
