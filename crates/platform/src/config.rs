//! The app's own files, in the user's configuration folder (one folder, `stacks`).

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use super::atomic;
use logic::lang::tr;

/// Name of the app's folder under the configuration folder.
const FOLDER: &str = "stacks";

/// What the names of the files of synced vaults start with.
const SYNC: &str = "sync-";

/// The files kept in the configuration folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    /// The vault (first line) and the recent notes: one path per line.
    Config,
    /// Layout of the navigation panel, and size of the window, on one line.
    Layout,
    /// Chosen appearance (theme, fonts, size): one `key=value` line per setting.
    Settings,
    /// Result of the last new-version check.
    Update,
    /// What is kept for each table (format, column widths).
    Tables,
    /// Changed shortcuts.
    Keys,
    /// Commands of the vaults' settings that the user let this computer run: one per line. Those of a git folder: `git` and
    /// their fingerprint.
    Commands,
    /// Panes of the window.
    Panes,
    /// The last panic.
    Crash,
    /// Door of the agent (port and secret).
    Agent,
    /// The vaults opened so far, to switch between them (`logic::vaults::read`).
    Vaults,
    /// What vault `id` had on screen when it was left (`logic::vaults::read_session`).
    Session(u32),
    /// The layouts named in vault `id` (`logic::layouts::read`).
    Layouts(u32),
    /// How the vault whose folder has this `folder_id` is synced. Its keys are not there (`secrets`).
    Sync(u64),
}

impl File {
    fn name(self) -> String {
        let name = match self {
            File::Config => "config",
            File::Layout => "layout",
            File::Settings => "settings",
            File::Update => "update",
            File::Tables => "tables",
            File::Keys => "keys",
            File::Commands => "commands",
            File::Panes => "panes",
            File::Crash => "crash",
            File::Agent => "agent",
            File::Vaults => "vaults",
            File::Session(id) => return format!("session-{id}"),
            File::Layouts(id) => return format!("layouts-{id}"),
            File::Sync(id) => return format!("{SYNC}{id:016x}"),
        };
        name.to_string()
    }
}

fn from_environment() -> PathBuf {
    let var = |key: &str| env::var_os(key).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    dir.unwrap_or_default()
}

/// The user's configuration folder, per platform. Read from the environment once; tests
/// move it under a temporary folder (`isolate`).
fn config_dir() -> PathBuf {
    #[cfg(any(test, feature = "testing"))]
    return match isolated_root() {
        Some(root) => root.join(".config"),
        None => from_environment(),
    };
    #[cfg(not(any(test, feature = "testing")))]
    {
        static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        DIR.get_or_init(from_environment).clone()
    }
}

/// The folder of what can be deleted at any time and is made again: the index of each vault.
pub fn cache_dir() -> PathBuf {
    #[cfg(any(test, feature = "testing"))]
    if let Some(root) = isolated_root() {
        return root.join(".config").join("cache").join(FOLDER);
    }
    let var = |key: &str| env::var_os(key).filter(|value| !value.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Caches"))
    } else {
        // The specification leaves out a path that is not absolute.
        var("XDG_CACHE_HOME").filter(|dir| dir.is_absolute()).or_else(|| var("HOME").map(|home| home.join(".cache")))
    };
    dir.unwrap_or_else(env::temp_dir).join(FOLDER)
}

/// The user's home folder (`USERPROFILE` on Windows, `HOME` elsewhere).
pub fn home() -> Option<PathBuf> {
    #[cfg(any(test, feature = "testing"))]
    if let Some(root) = isolated_root() {
        return Some(root.join(".config"));
    }
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Whether `root` is the user's home folder or holds it. Such a folder has keys, mail and passwords in
/// it: it is never sent to a server nor packed whole, and what programs made in it is not scanned.
pub fn holds_home(root: &Path) -> bool {
    // A test's vault holds the stand-in for the home folder (`isolate`): only the stand-in counts.
    #[cfg(any(test, feature = "testing"))]
    if isolated_root().is_some_and(|isolated| isolated == root) {
        return false;
    }
    home().is_some_and(|home| holds(root, &home))
}

fn holds(root: &Path, home: &Path) -> bool {
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // A home that is not set would be held by every folder.
    !home.as_os_str().is_empty() && real(home).starts_with(real(root))
}

/// Why git and the backup refuse such a vault.
pub fn home_refusal() -> &'static str {
    tr(
        "this vault is your home folder, or holds it: your private keys and passwords would go with it. Open a folder of notes as the vault first.",
        "ce coffre est votre dossier personnel, ou le contient : vos clés privées et vos mots de passe partiraient avec. Ouvrez d'abord un dossier de notes comme coffre.",
    )
}

/// Where tests put the home and config folders (both `<root>/.config`, as the environment variables
/// they replaced did), if one does.
#[cfg(any(test, feature = "testing"))]
static ISOLATED: std::sync::Mutex<Option<(PathBuf, std::thread::ThreadId)>> = std::sync::Mutex::new(None);
/// One test at a time moves the folders: the others wait for the guard to drop.
#[cfg(any(test, feature = "testing"))]
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Tests never touch the user's real folders: the last isolated root stays in force after its guard
/// drops (a window torn down later still writes its files there), and before any test isolated one,
/// a throwaway folder stands in. Another test thread (the runner names them `module::test`) never
/// sees the root of the isolated test: it would write its files there while the test reads them;
/// it gets the throwaway folder. The threads a test starts (unnamed) see its root.
///
/// The `stacks` binary that an integration test starts is built with `testing` too, and is given
/// folders of its own through the environment: `STACKS_TEST_ENV_FOLDERS` makes it read them.
#[cfg(any(test, feature = "testing"))]
fn isolated_root() -> Option<PathBuf> {
    let throwaway = || env::temp_dir().join(format!("stacks-test-home-{}", std::process::id()));
    let set = ISOLATED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    Some(match set {
        Some((root, owner)) => {
            let me = std::thread::current();
            let other_test = me.id() != owner && me.name().is_some_and(|name| name.contains("::"));
            if other_test { throwaway() } else { root }
        }
        None if env::var_os("STACKS_TEST_ENV_FOLDERS").is_some() => return None,
        None => throwaway(),
    })
}

/// Test: the config and home folders live under `root`, and no other test moves them until the guard
/// drops. No environment variable is touched (changing it while other threads read it is unsound);
/// the override is process-wide, not per thread, so that threads a test starts see it too.
#[cfg(any(test, feature = "testing"))]
pub fn isolate(root: &Path) -> Isolated {
    let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *ISOLATED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
        Some((root.to_path_buf(), std::thread::current().id()));
    Isolated(turn)
}

#[cfg(any(test, feature = "testing"))]
pub struct Isolated(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

/// Where `file` lives.
pub fn path(file: File) -> PathBuf {
    config_dir().join(FOLDER).join(file.name())
}

/// The content of `file`; empty if absent.
pub fn load(file: File) -> String {
    fs::read_to_string(path(file)).unwrap_or_default()
}

/// The name of a vault's folder in the cache and in `File::Sync`, from its real place: the same for every way to it, and
/// after a restart. Same rule as the index of `store` (`{:016x}` of this is the name of its folder).
pub fn folder_id(root: &Path) -> u64 {
    use sha2::{Digest, Sha256};
    let real = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let digest = Sha256::digest(real.as_os_str().as_encoded_bytes());
    digest[..8].iter().fold(0, |id, b| id << 8 | u64::from(*b))
}

/// Every vault this computer syncs: the files themselves are the list, so none can be on it and have no settings.
pub fn synced() -> Vec<File> {
    let entries = fs::read_dir(config_dir().join(FOLDER)).into_iter().flatten().flatten();
    let id = |entry: fs::DirEntry| {
        let name = entry.file_name();
        let file = File::Sync(u64::from_str_radix(name.to_str()?.strip_prefix(SYNC)?, 16).ok()?);
        // Not a file of another name that reads the same.
        (*file.name() == *name.to_str()?).then_some(file)
    };
    let mut files: Vec<File> = entries.filter_map(id).collect();
    files.sort_by_key(|file| file.name());
    files
}

/// The files of an SQLite database, those it keeps beside it first: an old log beside a new database would be taken for
/// its own.
fn of_database(database: &Path) -> [PathBuf; 3] {
    ["-wal", "-shm", ""].map(|end| {
        let mut name = database.as_os_str().to_owned();
        name.push(end);
        PathBuf::from(name)
    })
}

/// Puts a damaged database of the cache aside, as `<name>.damaged`. One is kept, the last: to look at, and no more.
pub fn set_aside(database: &Path) -> io::Result<()> {
    let aside = aside(database);
    remove(&aside)?;
    for (from, to) in of_database(database).iter().zip(of_database(&aside)) {
        absent_is_fine(fs::rename(from, to))?;
    }
    atomic::sync_dir(database);
    Ok(())
}

/// Removes a database of the cache, and the one put aside. Fine if there is none.
pub fn remove_database(database: &Path) -> io::Result<()> {
    remove(database)?;
    remove(&aside(database))
}

fn aside(database: &Path) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push(".damaged");
    PathBuf::from(name)
}

fn remove(database: &Path) -> io::Result<()> {
    of_database(database).iter().try_for_each(|file| absent_is_fine(fs::remove_file(file)))
}

fn absent_is_fine(done: io::Result<()>) -> io::Result<()> {
    done.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

/// Where `secrets` keeps its files. No other module goes there.
pub fn secrets_dir() -> PathBuf {
    config_dir().join(FOLDER).join("secrets")
}

/// Writes `file` (atomically, its folder created if needed).
pub fn save(file: File, text: &str) -> io::Result<()> {
    let path = path(file);
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    atomic::write(&path, text)
}

/// `save` for those who have no window to tell: a failure goes to the error output.
pub fn keep(file: File, text: &str) {
    if let Err(e) = save(file, text) {
        eprintln!("stacks: {} ({}): {e}", tr("config not saved", "config non enregistrée"), path(file).display());
    }
}

/// Removes `file`: a vault taken off the list leaves no session behind.
pub fn forget(file: File) {
    let _ = fs::remove_file(path(file));
}

/// (vault, open notes from most recent to oldest): one line each.
pub fn load_config() -> (Option<PathBuf>, Vec<PathBuf>) {
    let text = load(File::Config);
    let mut lines = text.lines().filter(|l| !l.is_empty()).map(PathBuf::from);
    (lines.next(), lines.collect())
}

pub fn save_config(vault: &Path, recent: &[PathBuf]) {
    let text: String = std::iter::once(vault)
        .chain(recent.iter().map(PathBuf::as_path))
        .map(|p| format!("{}\n", p.display()))
        .collect();
    keep(File::Config, &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolation_moves_the_folders_and_never_uses_the_real_ones() {
        let root = Path::new("/tmp/stacks-isolated-test");
        {
            let _guard = isolate(root);
            assert_eq!((config_dir(), home()), (root.join(".config"), Some(root.join(".config"))));
            assert_eq!(path(File::Keys), root.join(".config").join(FOLDER).join("keys"));
            assert_ne!(config_dir(), from_environment(), "never the user's folder");
        }
    }

    #[test]
    fn a_synced_vault_has_a_file_of_its_own_and_is_found_by_it() {
        let root = crate::scratch::TempDir::new("synced");
        let _guard = isolate(&root);
        assert_eq!(synced(), []);
        let (one, two) = (root.join("one"), root.join("two"));
        fs::create_dir_all(&one).unwrap();
        fs::create_dir_all(&two).unwrap();
        assert_ne!(folder_id(&one), folder_id(&two));
        assert_eq!(folder_id(&one), folder_id(&two.join("../one")), "the same folder by another way");
        let mut files = [File::Sync(folder_id(&one)), File::Sync(7)];
        for file in files {
            save(file, "x").unwrap();
        }
        for other in ["sync-7", "sync-+000000000000007", "sync-000000000000000G", "sync-00000000000000000"] {
            fs::write(path(File::Config).with_file_name(other), "").unwrap();
        }
        files.sort_by_key(|file| file.name());
        assert_eq!(synced(), files);
        assert_eq!(path(File::Sync(7)).file_name().unwrap(), "sync-0000000000000007");
    }

    #[test]
    fn a_folder_that_holds_the_home_folder_is_known() {
        let home = Path::new("/nowhere/home/ada");
        for (root, held) in [
            ("/nowhere/home/ada", true),
            ("/nowhere/home", true),
            ("/", true),
            ("/nowhere/home/ada/Notes", false),
            ("/nowhere/home/adam", false),
        ] {
            assert_eq!(holds(Path::new(root), home), held, "{root}");
        }
        assert!(!holds(Path::new("/"), Path::new("")), "no home folder is set");
    }
}
