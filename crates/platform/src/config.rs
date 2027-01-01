use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use super::atomic;
use logic::lang::tr;

const FOLDER: &str = "stacks";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Config,
    Layout,
    Settings,
    Update,
    Tables,
    Keys,
    Commands,
    Panes,
    Crash,
    Agent,
    Vaults,
    Session(u32),
    Layouts(u32),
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
        var("XDG_CACHE_HOME").filter(|dir| dir.is_absolute()).or_else(|| var("HOME").map(|home| home.join(".cache")))
    };
    dir.unwrap_or_else(env::temp_dir).join(FOLDER)
}

pub fn home() -> Option<PathBuf> {
    #[cfg(any(test, feature = "testing"))]
    if let Some(root) = isolated_root() {
        return Some(root.join(".config"));
    }
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn holds_home(root: &Path) -> bool {
    #[cfg(any(test, feature = "testing"))]
    if isolated_root().is_some_and(|isolated| isolated == root) {
        return false;
    }
    home().is_some_and(|home| holds(root, &home))
}

fn holds(root: &Path, home: &Path) -> bool {
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    !home.as_os_str().is_empty() && real(home).starts_with(real(root))
}

pub fn home_refusal() -> &'static str {
    tr(
        "this vault is your home folder, or holds it: your private keys and passwords would go with it. Open a folder of notes as the vault first.",
        "ce coffre est votre dossier personnel, ou le contient : vos clés privées et vos mots de passe partiraient avec. Ouvrez d'abord un dossier de notes comme coffre.",
    )
}

#[cfg(any(test, feature = "testing"))]
static ISOLATED: std::sync::Mutex<Option<(PathBuf, std::thread::ThreadId)>> = std::sync::Mutex::new(None);
#[cfg(any(test, feature = "testing"))]
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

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

#[cfg(any(test, feature = "testing"))]
pub fn isolate(root: &Path) -> Isolated {
    let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *ISOLATED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
        Some((root.to_path_buf(), std::thread::current().id()));
    Isolated(turn)
}

#[cfg(any(test, feature = "testing"))]
pub struct Isolated(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

pub fn path(file: File) -> PathBuf {
    config_dir().join(FOLDER).join(file.name())
}

pub fn load(file: File) -> String {
    fs::read_to_string(path(file)).unwrap_or_default()
}

pub fn save(file: File, text: &str) -> io::Result<()> {
    let path = path(file);
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    atomic::write(&path, text)
}

pub fn keep(file: File, text: &str) {
    if let Err(e) = save(file, text) {
        eprintln!("stacks: {} ({}): {e}", tr("config not saved", "config non enregistrée"), path(file).display());
    }
}

pub fn forget(file: File) {
    let _ = fs::remove_file(path(file));
}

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
