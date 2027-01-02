use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use logic::lang::tr;

mod orders;
pub use orders::{Orders, orders};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Odd {
    Merging,
    Detached,
    NoUpstream,
    Locked,
    Inside,
    Home,
    Unsettled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    Missing,
    Odd(Odd),
    Told(String),
}

impl Fail {
    pub fn text(&self) -> String {
        let text = match self {
            Fail::Told(text) => return text.clone(),
            Fail::Missing if cfg!(target_os = "macos") => tr(
                "git is not installed: open the Terminal, run \"xcode-select --install\", then try again.",
                "git n'est pas installé : ouvrez le Terminal, lancez « xcode-select --install », puis réessayez.",
            ),
            Fail::Missing => tr(
                "git is not installed: install it (git-scm.com, or your package manager), then try again.",
                "git n'est pas installé : installez-le (git-scm.com, ou votre gestionnaire de paquets), puis réessayez.",
            ),
            Fail::Odd(Odd::Merging) => tr(
                "a merge or a rebase is in progress in this repository: finish it or abort it with git first.",
                "une fusion ou un rebase est en cours dans ce dépôt : termine-le ou abandonne-le avec git d'abord.",
            ),
            Fail::Odd(Odd::Detached) => tr(
                "the repository is not on a branch (detached HEAD).",
                "le dépôt n'est sur aucune branche (HEAD détachée).",
            ),
            Fail::Odd(Odd::NoUpstream) => tr(
                "the branch follows no branch of the server: run \"git push -u origin <branch>\" once.",
                "la branche ne suit aucune branche du serveur : lance « git push -u origin <branche> » une fois.",
            ),
            Fail::Odd(Odd::Locked) => tr(
                "another git is working in this repository (index.lock): try again when it is done.",
                "un autre git travaille dans ce dépôt (index.lock) : réessayez quand il a fini.",
            ),
            Fail::Odd(Odd::Inside) => tr(
                "the vault is a folder of a larger git repository: syncing would commit the whole repository.",
                "le coffre est un dossier d'un dépôt git plus grand : synchroniser en commiterait tout le dépôt.",
            ),
            Fail::Odd(Odd::Home) => crate::config::home_refusal(),
            Fail::Odd(Odd::Unsettled) => tr(
                "a conflict could not be settled by keeping both versions (a rename against an edit, a folder with a git of its own): nothing was changed, merge with git.",
                "un conflit ne se règle pas en gardant les deux versions (renommage contre modification, dossier qui a son propre git) : rien n'a changé, fusionne avec git.",
            ),
        };
        text.to_string()
    }
}

#[derive(Debug, PartialEq)]
pub struct Merged {
    pub sent: usize,
    pub received: usize,
    pub conflicts: Vec<PathBuf>,
    pub ahead: bool,
}

#[derive(Debug, PartialEq)]
pub enum Pushed {
    Done,
    Rejected,
}

pub fn counts(out: &str) -> Option<(usize, usize)> {
    let mut numbers = out.split_whitespace().map(str::parse::<usize>);
    match (numbers.next(), numbers.next()) {
        (Some(Ok(ahead)), Some(Ok(behind))) => Some((ahead, behind)),
        _ => None,
    }
}

fn unmerged(out: &str) -> Vec<(String, [bool; 3])> {
    let mut files: Vec<(String, [bool; 3])> = Vec::new();
    for entry in out.split('\0').filter(|entry| !entry.is_empty()) {
        let Some((meta, path)) = entry.split_once('\t') else { continue };
        let Some(stage) = meta
            .rsplit(' ')
            .next()
            .and_then(|stage| stage.parse::<usize>().ok())
            .filter(|stage| (1..=3).contains(stage))
        else {
            continue;
        };
        match files.iter_mut().find(|(known, _)| known == path) {
            Some((_, stages)) => stages[stage - 1] = true,
            None => {
                let mut stages = [false; 3];
                stages[stage - 1] = true;
                files.push((path.to_string(), stages));
            }
        }
    }
    files
}

const LONGEST: usize = 245;

fn conflict_path(path: &Path, date: &str, host: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mark = if host.is_empty() { format!("conflict {date}") } else { format!("conflict {date} {host}") };
    let end = match path.extension() {
        Some(extension) => format!(" ({mark}).{}", extension.to_string_lossy()),
        None => format!(" ({mark})"),
    };
    let room = LONGEST.saturating_sub(end.len());
    let cut = stem[..stem.floor_char_boundary(room)].trim_end();
    path.with_file_name(format!("{cut}{end}"))
}

pub fn free_conflict_path(path: &Path, date: &str, host: &str) -> PathBuf {
    let named = conflict_path(path, date, host);
    let stem = named.file_stem().unwrap_or_default().to_string_lossy();
    let extension = named.extension().map(|e| e.to_string_lossy()).unwrap_or_default();
    super::atomic::free_path(named.parent().unwrap_or(Path::new("")), &stem, &extension)
}

pub fn explain(stderr: &str) -> String {
    let low = stderr.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| low.contains(part));
    if has(&[
        "authentication failed",
        "permission denied",
        "could not read username",
        "terminal prompts disabled",
        "invalid username or password",
    ]) {
        return tr(
            "the server refused the sign-in: check the key or the password git uses for this repository.",
            "le serveur a refusé la connexion : vérifiez la clé ou le mot de passe que git utilise pour ce dépôt.",
        )
        .to_string();
    }
    if has(&[
        "could not resolve host",
        "unable to access",
        "timed out",
        "operation too slow",
        "timeout, server",
        "network is unreachable",
        "connection refused",
        "could not read from remote",
    ]) {
        return tr(
            "the server cannot be reached: check the network.",
            "le serveur est injoignable : vérifiez le réseau.",
        )
        .to_string();
    }
    let last = stderr.lines().rev().map(str::trim).find(|line| !line.is_empty()).unwrap_or("git failed");
    last.trim_start_matches("fatal: ").trim_start_matches("error: ").to_string()
}

fn placeholder(stderr: &str) -> bool {
    let first = stderr.trim_start();
    first.starts_with("xcode-select:") || first.starts_with("xcrun: error: invalid active developer path")
}

pub fn folder_of(url: &str) -> String {
    let last = url.trim().trim_end_matches('/').rsplit(['/', ':', '\\']).next().unwrap_or_default();
    let name = last.strip_suffix(".git").unwrap_or(last).trim();
    if name.is_empty() { "vault".to_string() } else { name.to_string() }
}

pub fn host() -> String {
    let named = crate::command("hostname").stdin(Stdio::null()).output().ok().filter(|out| out.status.success());
    named.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string()).unwrap_or_default()
}

const SILENCE: u32 = if cfg!(test) { 3 } else { 60 };

const SSH: &str = "ssh -oBatchMode=yes -oConnectTimeout=20 -oServerAliveInterval=20 -oServerAliveCountMax=3";

fn call(root: &Path, args: &[&str]) -> Result<Output, Fail> {
    let mut command = crate::command("git");
    command.current_dir(root).args(["-c", "core.quotepath=off", "-c", "core.autocrlf=false"]);
    command.args(["-c", "http.lowSpeedLimit=1", "-c", &format!("http.lowSpeedTime={SILENCE}")]).args(args);
    command.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C").stdin(Stdio::null());
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        command.env("GIT_SSH_COMMAND", SSH);
    }
    #[cfg(any(test, feature = "testing"))]
    {
        let empty = std::env::temp_dir().join("stacks-test-gitconfig");
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(&empty);
        command.env("GIT_CONFIG_GLOBAL", empty).env("GIT_CONFIG_NOSYSTEM", "1");
    }
    let out = command.output().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Fail::Missing,
        _ => Fail::Told(e.to_string()),
    })?;
    match !out.status.success() && placeholder(&String::from_utf8_lossy(&out.stderr)) {
        true => Err(Fail::Missing),
        false => Ok(out),
    }
}

fn run(root: &Path, args: &[&str]) -> Result<String, Fail> {
    let out = call(root, args)?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string()),
        false => Err(Fail::Told(explain(&String::from_utf8_lossy(&out.stderr)))),
    }
}

fn holds(root: &Path, args: &[&str]) -> Result<bool, Fail> {
    Ok(call(root, args)?.status.success())
}

pub fn linked(root: &Path) -> Result<bool, Fail> {
    not_home(root)?;
    let out = call(root, &["rev-parse", "--show-toplevel"])?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return if why.contains("not a git repository") { Ok(false) } else { Err(Fail::Told(explain(&why))) };
    }
    let top = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    if std::fs::canonicalize(top).ok() != std::fs::canonicalize(root).ok() {
        return Err(Fail::Odd(Odd::Inside));
    }
    Ok(!run(root, &["remote"])?.is_empty())
}

pub fn remote(root: &Path) -> Option<String> {
    let name = run(root, &["remote"]).ok()?.lines().next()?.to_string();
    run(root, &["remote", "get-url", &name]).ok().filter(|url| !url.is_empty())
}

fn not_home(root: &Path) -> Result<(), Fail> {
    if crate::config::holds_home(root) { Err(Fail::Odd(Odd::Home)) } else { Ok(()) }
}

fn git_dir(root: &Path) -> Result<PathBuf, Fail> {
    run(root, &["rev-parse", "--absolute-git-dir"]).map(PathBuf::from)
}

fn usual(root: &Path) -> Result<(), Fail> {
    not_home(root)?;
    let dir = git_dir(root)?;
    if dir.join("index.lock").exists() {
        return Err(Fail::Odd(Odd::Locked));
    }
    if ["MERGE_HEAD", "rebase-merge", "rebase-apply"].iter().any(|mark| dir.join(mark).exists()) {
        return Err(Fail::Odd(Odd::Merging));
    }
    if !holds(root, &["symbolic-ref", "-q", "HEAD"])? {
        return Err(Fail::Odd(Odd::Detached));
    }
    if !holds(root, &["rev-parse", "-q", "--verify", "@{u}"])? {
        return Err(Fail::Odd(Odd::NoUpstream));
    }
    Ok(())
}

fn signature(root: &Path) -> Vec<&'static str> {
    match run(root, &["config", "user.email"]).unwrap_or_default().is_empty() {
        true => vec!["-c", "user.name=Stacks", "-c", "user.email=stacks@localhost"],
        false => Vec::new(),
    }
}

fn commit(root: &Path, extra: &[&str]) -> Result<(), Fail> {
    run(root, &["add", "-A"])?;
    let unborn = !holds(root, &["rev-parse", "-q", "--verify", "HEAD"])?;
    if holds(root, &["diff", "--cached", "--quiet"])? && !unborn && extra.is_empty() {
        return Ok(());
    }
    let mut args = signature(root);
    args.extend(["commit", "-q"]);
    match extra.is_empty() {
        true => args.extend(["--allow-empty", "-m", "Stacks: sync"]),
        false => args.extend(extra),
    }
    run(root, &args).map(drop)
}

pub fn save(root: &Path) -> Result<Vec<PathBuf>, Fail> {
    let copies = resume(root)?;
    usual(root)?;
    commit(root, &[])?;
    Ok(copies)
}

pub fn fetch(root: &Path) -> Result<(), Fail> {
    run(root, &["fetch", "-q"]).map(drop)
}

const MARK: &str = "stacks-merge";

type Unmerged = Vec<(String, [bool; 3])>;

fn unsettled(root: &Path) -> Result<Unmerged, Fail> {
    run(root, &["ls-files", "-u", "-z"]).map(|out| unmerged(&out))
}

pub fn merge(root: &Path, date: &str, host: &str) -> Result<Merged, Fail> {
    let mut conflicts = save(root)?;
    let count = |range: &str| run(root, &["diff", "--name-only", range]).map(|out| out.lines().count());
    let (sent, received) = (count("@{u}...HEAD")?, count("HEAD...@{u}")?);
    let (ahead, behind) =
        counts(&run(root, &["rev-list", "--left-right", "--count", "HEAD...@{u}"])?).unwrap_or_default();
    if behind > 0 && ahead == 0 {
        run(root, &["merge", "-q", "--ff-only", "@{u}"])?;
    } else if behind > 0 {
        let mark = git_dir(root)?.join(MARK);
        let started = start(root, &mark, date, host);
        let settled = started.and_then(|(out, files)| {
            if !out.status.success() && files.is_empty() {
                return Err(Fail::Told(explain(&String::from_utf8_lossy(&out.stderr))));
            }
            let copies = settle(root, &files, date, host, true)?;
            if !files.is_empty()
                && let Err(e) = commit(root, &["--no-edit"])
            {
                forget(&copies);
                return Err(e);
            }
            Ok(copies)
        });
        if settled.is_err() {
            abort(root)?;
        }
        std::fs::remove_file(&mark).ok();
        conflicts.extend(settled?);
    }
    let ahead = counts(&run(root, &["rev-list", "--left-right", "--count", "HEAD...@{u}"])?)
        .is_some_and(|(ahead, _)| ahead > 0);
    Ok(Merged { sent, received, conflicts, ahead })
}

fn start(root: &Path, mark: &Path, date: &str, host: &str) -> Result<(Output, Unmerged), Fail> {
    let (ours, theirs) = (run(root, &["rev-parse", "HEAD"])?, run(root, &["rev-parse", "@{u}"])?);
    crate::atomic::write(mark, format!("{ours}\n{theirs}\n{date}\n{host}\n")).map_err(told)?;
    let mut args = signature(root);
    args.extend(["merge", "-q", "--no-edit", "@{u}"]);
    let out = call(root, &args)?;
    let files = if out.status.success() { Vec::new() } else { unsettled(root)? };
    Ok((out, files))
}

fn told(e: std::io::Error) -> Fail {
    Fail::Told(logic::lang::io_reason(&e))
}

fn abort(root: &Path) -> Result<(), Fail> {
    if git_dir(root)?.join("MERGE_HEAD").exists() {
        run(root, &["merge", "--abort"])?;
    }
    Ok(())
}

fn forget(copies: &[PathBuf]) {
    for copy in copies {
        std::fs::remove_file(copy).ok();
    }
}

fn settle(root: &Path, files: &Unmerged, date: &str, host: &str, fresh: bool) -> Result<Vec<PathBuf>, Fail> {
    if !files.iter().all(|(_, stages)| matches!(stages, [_, true, true] | [true, true, false] | [true, false, true])) {
        return Err(Fail::Odd(Odd::Unsettled));
    }
    let theirs = files.iter().filter(|(_, stages)| matches!(stages, [_, true, true]));
    let theirs = theirs.map(|(path, _)| blob(root, &format!(":3:{path}")).map_err(|_| Fail::Odd(Odd::Unsettled)));
    let mut theirs = theirs.collect::<Result<Vec<_>, _>>()?.into_iter();
    let mut copies = Vec::new();
    let settled = files.iter().try_for_each(|(path, stages)| {
        let mine = match stages {
            [true, true, false] => return Ok(()),
            [_, true, true] => {
                copies.push(keep_beside(&root.join(path), &theirs.next().unwrap_or_default(), date, host, fresh)?);
                "--ours"
            }
            _ => "--theirs",
        };
        if !fresh && let Some(written) = written_since(root, path)? {
            if !has_markers(&written) {
                return Ok(());
            }
            copies.push(keep_beside(&root.join(path), &written, date, host, fresh)?);
        }
        run(root, &["checkout", "-q", mine, "--", path]).map(drop)
    });
    if settled.is_err() && fresh {
        forget(&copies);
    }
    settled.map(|()| copies)
}

fn keep_beside(path: &Path, bytes: &[u8], date: &str, host: &str, fresh: bool) -> Result<PathBuf, Fail> {
    let named = conflict_path(path, date, host);
    if !fresh && std::fs::read(&named).is_ok_and(|there| there == bytes) {
        return Ok(named);
    }
    let free = free_conflict_path(path, date, host);
    crate::atomic::write(&free, bytes).map_err(told)?;
    Ok(free)
}

fn blob(root: &Path, name: &str) -> Result<Vec<u8>, Fail> {
    let out = call(root, &["show", name])?;
    match out.status.success() {
        true => Ok(out.stdout),
        false => Err(Fail::Told(explain(&String::from_utf8_lossy(&out.stderr)))),
    }
}

fn written_since(root: &Path, path: &str) -> Result<Option<Vec<u8>>, Fail> {
    if !root.join(path).is_file() {
        return Ok(None);
    }
    let now = run(root, &["hash-object", "--", path])?;
    let known = [format!("AUTO_MERGE:{path}"), format!(":2:{path}"), format!(":3:{path}")];
    if known.iter().any(|name| run(root, &["rev-parse", "-q", "--verify", name]).is_ok_and(|id| id == now)) {
        return Ok(None);
    }
    std::fs::read(root.join(path)).map(Some).map_err(told)
}

fn has_markers(text: &[u8]) -> bool {
    text.split(|&byte| byte == b'\n').any(|line| line.starts_with(b"<<<<<<< ") || line.starts_with(b">>>>>>> "))
}

fn resume(root: &Path) -> Result<Vec<PathBuf>, Fail> {
    not_home(root)?;
    let dir = git_dir(root)?;
    let Ok(mark) = std::fs::read_to_string(dir.join(MARK)) else { return Ok(Vec::new()) };
    if dir.join("index.lock").exists() {
        return Err(Fail::Odd(Odd::Locked));
    }
    let mut lines = mark.lines().map(str::to_string);
    let mut line = || lines.next().unwrap_or_default();
    let (ours, theirs, date, host) = (line(), line(), line(), line());
    let files = unsettled(root)?;
    let bringing = std::fs::read_to_string(dir.join("MERGE_HEAD")).ok();
    let going = bringing.as_ref().map_or(!files.is_empty(), |head| head.trim() == theirs);
    let mut copies = Vec::new();
    if going && run(root, &["rev-parse", "HEAD"])? == ours {
        match settle(root, &files, &date, &host, false) {
            Ok(kept) => {
                copies = kept;
                commit(root, &["--allow-empty", "-m", "Stacks: sync"])?;
            }
            Err(Fail::Odd(Odd::Unsettled)) => {
                for (path, _) in &files {
                    if written_since(root, path)?.is_some() {
                        return Err(Fail::Odd(Odd::Merging));
                    }
                }
                abort(root)?;
            }
            Err(e) => return Err(e),
        }
    }
    std::fs::remove_file(dir.join(MARK)).ok();
    Ok(copies)
}

pub fn push(root: &Path) -> Result<Pushed, Fail> {
    let out = call(root, &["push", "-q"])?;
    let stderr = String::from_utf8_lossy(&out.stderr).to_lowercase();
    match out.status.success() {
        true => Ok(Pushed::Done),
        false if ["rejected", "non-fast-forward", "fetch first"].iter().any(|mark| stderr.contains(mark)) => {
            Ok(Pushed::Rejected)
        }
        false => Err(Fail::Told(explain(&stderr))),
    }
}

fn ignoring_trash(file: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if bytes.split(|&byte| byte == b'\n').any(|line| line.trim_ascii() == b".trash/") {
        return Ok(None);
    }
    let end: &[u8] = if bytes.windows(2).any(|pair| pair == b"\r\n") { b"\r\n" } else { b"\n" };
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.extend(end);
    }
    bytes.extend(b".trash/");
    bytes.extend(end);
    Ok(Some(bytes))
}

pub fn connect(root: &Path, url: &str) -> Result<(), Fail> {
    not_home(root)?;
    let ignore = root.join(".gitignore");
    let ignored = ignoring_trash(&ignore).map_err(|e| Fail::Told(format!(".gitignore: {e}")))?;
    if !call(root, &["rev-parse", "--show-toplevel"])?.status.success() && !holds(root, &["init", "-q", "-b", "main"])?
    {
        run(root, &["init", "-q"])?;
    }
    linked(root)?;
    if let Some(ignored) = ignored {
        crate::atomic::write(&ignore, ignored).map_err(|e| Fail::Told(e.to_string()))?;
    }
    let verb = if run(root, &["remote"])?.lines().any(|name| name == "origin") { "set-url" } else { "add" };
    run(root, &["remote", verb, "origin", url])?;
    commit(root, &[])?;
    let out = call(root, &["push", "-q", "-u", "origin", "HEAD"])?;
    let stderr = String::from_utf8_lossy(&out.stderr).to_lowercase();
    match out.status.success() {
        true => Ok(()),
        false if ["rejected", "non-fast-forward", "fetch first"].iter().any(|mark| stderr.contains(mark)) => Err(Fail::Told(
            tr(
                "this repository already holds something: use \"Clone a vault\" to get it, or connect an empty one.",
                "ce dépôt contient déjà quelque chose : utilise « Cloner un coffre » pour le récupérer, ou relie un dépôt vide.",
            )
            .to_string(),
        )),
        false => Err(Fail::Told(explain(&stderr))),
    }
}

pub fn clone(url: &str, into: &Path) -> Result<(), Fail> {
    let parent = into.parent().unwrap_or(Path::new("."));
    run(parent, &["clone", "-q", "--", url, &into.to_string_lossy()]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::TempDir;
    use std::fs;

    #[test]
    fn reads_what_git_prints() {
        assert_eq!(counts("2\t1\n"), Some((2, 1)));
        assert_eq!(counts("0\t0"), Some((0, 0)));
        assert_eq!(counts("fatal: no upstream"), None);
        let listed = "100644 f0f2 1\tCafé.md\x00100644 3b18 2\tCafé.md\x00100644 c995 3\tCafé.md\x00100644 587b 1\tdir/gone.md\x00100644 cf76 3\tdir/gone.md\0";
        assert_eq!(
            unmerged(listed),
            [("Café.md".to_string(), [true, true, true]), ("dir/gone.md".to_string(), [true, false, true])]
        );
        assert!(unmerged("").is_empty());
    }

    #[test]
    fn knows_the_git_that_only_says_it_is_missing() {
        assert!(placeholder("xcode-select: note: No developer tools were found, requesting install.\n"));
        assert!(placeholder("xcrun: error: invalid active developer path (/Library/Developer/CommandLineTools)\n"));
        assert!(!placeholder("fatal: not a git repository (or any of the parent directories): .git\n"));
        assert!(!placeholder("fatal: unable to access 'https://x/xcode-select: notes.git'\n"));
    }

    #[test]
    fn a_repository_that_cannot_be_read_is_told() {
        let vault = TempDir::new("git-unreadable");
        assert_eq!(linked(&vault), Ok(false));
        fs::write(vault.join(".git"), "nothing git knows\n").unwrap();
        assert!(matches!(linked(&vault), Err(Fail::Told(why)) if why.contains(".git")));
    }

    #[test]
    fn names_the_other_version() {
        assert_eq!(
            conflict_path(Path::new("dir/Note.md"), "2026-10-09", "laptop"),
            Path::new("dir/Note (conflict 2026-10-09 laptop).md")
        );
        assert_eq!(conflict_path(Path::new("Note.md"), "2026-10-09", ""), Path::new("Note (conflict 2026-10-09).md"));
        assert_eq!(
            conflict_path(Path::new("no extension"), "2026-10-09", "pc"),
            Path::new("no extension (conflict 2026-10-09 pc)")
        );
        for (host, stem) in [("laptop", "Note"), ("", "My (project)")] {
            let copy = conflict_path(&Path::new("dir").join(format!("{stem}.md")), "2026-10-09", host);
            let copy = copy.file_stem().unwrap().to_string_lossy();
            assert_eq!(logic::health::conflict_of(&copy), Some(stem));
            assert_eq!(logic::health::conflict_of(&format!("{copy} 2")), Some(stem));
        }
    }

    #[test]
    fn explains_a_failure() {
        let auth = explain(
            "remote: Invalid username or password.\nfatal: Authentication failed for 'https://example.org/notes.git/'\n",
        );
        assert_eq!(
            auth,
            explain("git@example.org: Permission denied (publickey).\nfatal: Could not read from remote repository.\n")
        );
        let network =
            explain("fatal: unable to access 'https://example.org/notes.git/': Could not resolve host: example.org\n");
        assert_eq!(
            network,
            explain(
                "ssh: connect to host example.org port 22: Connection timed out\nfatal: Could not read from remote repository.\n"
            )
        );
        for silent in [
            "error: RPC failed; curl 28 Operation too slow. Less than 1 bytes/sec transferred the last 60 seconds\nfatal: expected flush after ref listing\n",
            "Timeout, server example.org not responding.\nfatal: early EOF\n",
        ] {
            assert_eq!(network, explain(silent));
        }
        assert_ne!(auth, network);
        assert_eq!(
            explain("hint: a\nfatal: refusing to merge unrelated histories\n\n"),
            "refusing to merge unrelated histories"
        );
    }

    #[test]
    fn names_the_folder_of_a_clone() {
        assert_eq!(folder_of("git@github.com:me/notes.git"), "notes");
        assert_eq!(folder_of("https://example.org/me/My notes/"), "My notes");
        assert_eq!(folder_of("/srv/git/vault.git"), "vault");
        assert_eq!(folder_of(r"C:\Users\me\café\notes.git"), "notes");
        assert_eq!(folder_of(""), "vault");
    }

    struct Lab {
        base: TempDir,
        a: PathBuf,
        b: PathBuf,
    }

    impl Lab {
        fn new(name: &str) -> Self {
            let base = TempDir::new(&format!("git-{name}"));
            let (remote, a, b) = (base.join("remote.git"), base.join("a"), base.join("b"));
            fs::create_dir_all(&remote).unwrap();
            fs::create_dir_all(&a).unwrap();
            run(&remote, &["init", "--bare", "-b", "main"]).unwrap();
            fs::write(a.join("Note.md"), "# Note\n\none\ntwo\nthree\n").unwrap();
            fs::create_dir_all(a.join(".trash")).unwrap();
            fs::write(a.join(".trash/Old.md"), "thrown away").unwrap();
            assert_eq!(linked(&a), Ok(false));
            connect(&a, remote.to_str().unwrap()).unwrap();
            assert_eq!(linked(&a), Ok(true));
            clone(remote.to_str().unwrap(), &b).unwrap();
            Self { base, a, b }
        }

        fn sync(&self, root: &Path) -> Merged {
            for _ in 0..3 {
                save(root).unwrap();
                fetch(root).unwrap();
                let merged = merge(root, "2026-10-09", "pc").unwrap();
                if !merged.ahead || push(root).unwrap() == Pushed::Done {
                    return merged;
                }
            }
            panic!("always refused");
        }

        fn files(&self, root: &Path) -> Vec<(String, String)> {
            let mut files: Vec<(String, String)> = fs::read_dir(root)
                .unwrap()
                .flatten()
                .filter(|entry| entry.path().is_file())
                .map(|entry| {
                    (entry.file_name().to_string_lossy().to_string(), fs::read_to_string(entry.path()).unwrap())
                })
                .collect();
            files.sort();
            files
        }
    }

    #[test]
    fn two_machines_end_up_identical() {
        let lab = Lab::new("merge");
        assert_eq!(fs::read_to_string(lab.a.join(".gitignore")).unwrap(), ".trash/\n");
        assert!(lab.b.join("Note.md").is_file() && !lab.b.join(".trash").exists());
        let idle = lab.sync(&lab.a);
        assert_eq!((idle.sent, idle.received, idle.conflicts.len()), (0, 0, 0));
        fs::write(lab.a.join("Note.md"), "# Note\n\nONE\ntwo\nthree\n").unwrap();
        fs::write(lab.a.join("From A.md"), "a").unwrap();
        fs::write(lab.b.join("Note.md"), "# Note\n\none\ntwo\nTHREE\n").unwrap();
        fs::write(lab.b.join("Café from B.md"), "b").unwrap();
        let sent = lab.sync(&lab.a);
        assert_eq!((sent.sent, sent.received), (2, 0));
        let both = lab.sync(&lab.b);
        assert_eq!((both.sent, both.received, both.conflicts.len()), (2, 2, 0));
        let last = lab.sync(&lab.a);
        assert_eq!((last.sent, last.received), (0, 2));
        assert_eq!(lab.files(&lab.a), lab.files(&lab.b));
        assert_eq!(fs::read_to_string(lab.a.join("Note.md")).unwrap(), "# Note\n\nONE\ntwo\nTHREE\n");
        assert!(lab.a.join("Café from B.md").is_file());
    }

    #[test]
    fn a_conflict_keeps_both_versions() {
        let lab = Lab::new("conflict");
        fs::write(lab.b.join("Other.md"), "x\n").unwrap();
        lab.sync(&lab.b);
        lab.sync(&lab.a);
        fs::write(lab.a.join("Note.md"), "# Note\n\none\nA\nthree\n").unwrap();
        fs::remove_file(lab.a.join("Other.md")).unwrap();
        fs::write(lab.b.join("Note.md"), "# Note\n\none\nB\nthree\n").unwrap();
        fs::write(lab.b.join("Other.md"), "x\nwritten at café B\n").unwrap();
        lab.sync(&lab.a);
        let merged = lab.sync(&lab.b);
        let other = lab.b.join("Note (conflict 2026-10-09 pc).md");
        assert_eq!(merged.conflicts, std::slice::from_ref(&other));
        assert_eq!(fs::read_to_string(lab.b.join("Note.md")).unwrap(), "# Note\n\none\nB\nthree\n");
        assert_eq!(fs::read_to_string(&other).unwrap(), "# Note\n\none\nA\nthree\n");
        assert_eq!(fs::read_to_string(lab.b.join("Other.md")).unwrap(), "x\nwritten at café B\n");
        lab.sync(&lab.a);
        assert_eq!(lab.files(&lab.a), lab.files(&lab.b));
        assert!(lab.files(&lab.a).iter().all(|(_, text)| !text.contains("<<<<<<<")));
        fs::write(lab.a.join("Note.md"), "A2\n").unwrap();
        fs::write(lab.b.join("Note.md"), "B2\n").unwrap();
        lab.sync(&lab.a);
        let again = lab.sync(&lab.b);
        assert_eq!(again.conflicts, [lab.b.join("Note (conflict 2026-10-09 pc) 2.md")]);
        assert_eq!(fs::read_to_string(&other).unwrap(), "# Note\n\none\nA\nthree\n");
    }

    #[test]
    fn a_silent_server_does_not_hold_the_sync_for_ever() {
        let lab = Lab::new("silent");
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/vault.git", silent.local_addr().unwrap());
        run(&lab.a, &["remote", "set-url", "origin", &url]).unwrap();
        let (told, heard) = std::sync::mpsc::channel();
        let root = lab.a.clone();
        std::thread::spawn(move || told.send((fetch(&root), push(&root))));
        let (fetched, pushed) = heard.recv_timeout(std::time::Duration::from_secs(60)).expect("git gives up");
        let why = Fail::Told(explain("timed out"));
        assert_eq!((fetched, pushed), (Err(why.clone()), Err(why)));
        drop(silent);
    }

    #[test]
    fn a_version_git_cannot_show_is_not_given_as_an_empty_copy() {
        let lab = Lab::new("unreadable-side");
        let link = |root: &Path, id: char| {
            let id = id.to_string().repeat(40);
            run(root, &["update-index", "--add", "--cacheinfo", &format!("160000,{id},Sub")]).unwrap();
            run(root, &["-c", "user.name=x", "-c", "user.email=x@x", "commit", "-q", "-m", "sub"]).unwrap();
        };
        link(&lab.a, 'a');
        push(&lab.a).unwrap();
        link(&lab.b, 'b');
        fetch(&lab.b).unwrap();
        fs::create_dir_all(lab.b.join("Sub")).unwrap();
        let merged = merge(&lab.b, "2026-10-09", "pc");
        let copy = lab.b.join("Sub (conflict 2026-10-09 pc)");
        assert!(!copy.exists(), "{merged:?}, copy: {:?}", fs::read(&copy));
        assert_eq!(merged, Err(Fail::Odd(Odd::Unsettled)));
        assert!(!lab.b.join(".git/MERGE_HEAD").exists(), "the merge is given up");
    }

    #[test]
    fn what_is_typed_while_fetching_is_merged_too() {
        let lab = Lab::new("typing");
        fs::write(lab.b.join("Façade.md"), "from B").unwrap();
        lab.sync(&lab.b);
        save(&lab.a).unwrap();
        fetch(&lab.a).unwrap();
        fs::write(lab.a.join("Note.md"), "# Note\n\ntyped while receiving\n").unwrap();
        let merged = merge(&lab.a, "2026-10-09", "pc").unwrap();
        assert_eq!((merged.received, merged.ahead), (1, true));
        assert_eq!(fs::read_to_string(lab.a.join("Note.md")).unwrap(), "# Note\n\ntyped while receiving\n");
        assert_eq!(push(&lab.a), Ok(Pushed::Done));
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        let lab = Lab::new("odd");
        let head = run(&lab.a, &["rev-parse", "HEAD"]).unwrap();
        run(&lab.a, &["checkout", "--detach", "-q"]).unwrap();
        fs::write(lab.a.join("Note.md"), "in progress").unwrap();
        assert_eq!(save(&lab.a), Err(Fail::Odd(Odd::Detached)));
        assert_eq!(run(&lab.a, &["rev-parse", "HEAD"]).unwrap(), head);
        assert_eq!(fs::read_to_string(lab.a.join("Note.md")).unwrap(), "in progress");
        let lock = lab.b.join(".git/index.lock");
        fs::write(&lock, "").unwrap();
        assert_eq!(save(&lab.b), Err(Fail::Odd(Odd::Locked)));
        fs::remove_file(lock).unwrap();
        let inner = lab.b.join("subfolder");
        fs::create_dir_all(&inner).unwrap();
        assert_eq!(linked(&inner), Err(Fail::Odd(Odd::Inside)));
        let plain = lab.base.join("plain");
        fs::create_dir_all(&plain).unwrap();
        assert_eq!(linked(&plain), Ok(false));
        fs::write(plain.join("x.md"), "x").unwrap();
        assert!(connect(&plain, lab.base.join("remote.git").to_str().unwrap()).is_err());
        assert_eq!(fs::read_to_string(plain.join("x.md")).unwrap(), "x");
    }

    #[test]
    fn connecting_adds_one_line_to_gitignore_and_keeps_the_rest() {
        let base = TempDir::new("git-ignore");
        let file = base.join(".gitignore");
        for (known, after) in [
            (&b"caf\xe9/\nkeys"[..], Some(&b"caf\xe9/\nkeys\n.trash/\n"[..])),
            (b"a/\r\nb/\r\n", Some(b"a/\r\nb/\r\n.trash/\r\n")),
            (b"", Some(b".trash/\n")),
            (b"a\n.trash/\r\nb", None),
        ] {
            fs::write(&file, known).unwrap();
            assert_eq!(ignoring_trash(&file).unwrap().as_deref(), after);
        }
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(matches!(connect(&base, "/nowhere"), Err(Fail::Told(_))));
        assert!(file.is_dir() && !base.join(".git").exists());
    }

    #[test]
    fn the_home_folder_is_never_sent_nor_packed() {
        let base = TempDir::new("git-home");
        let _guard = crate::config::isolate(&base);
        let home = base.join(".config");
        fs::create_dir_all(home.join("Notes")).unwrap();
        let refused = Err(Fail::Odd(Odd::Home));
        assert_eq!(connect(&home, "/nowhere"), refused);
        assert_eq!((linked(&home), save(&home)), (Err(Fail::Odd(Odd::Home)), Err(Fail::Odd(Odd::Home))));
        assert!(!home.join(".git").exists());
        let out = base.join("out");
        fs::create_dir_all(&out).unwrap();
        assert!(crate::backup::backup(&home, &out, "2026-10-09").is_err());
        assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
        assert_eq!(linked(&home.join("Notes")), Ok(false));
    }
}

#[cfg(test)]
mod halfway {
    use super::*;
    use crate::scratch::TempDir;
    use std::fs;

    fn apart(base: &Path, name: &str) -> PathBuf {
        let srv = base.join("srv.git");
        fs::create_dir_all(&srv).unwrap();
        run(&srv, &["init", "-q", "--bare", "-b", "main"]).unwrap();
        let (a, b) = (base.join("a"), base.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::write(a.join(name), "one\n").unwrap();
        connect(&a, srv.to_str().unwrap()).unwrap();
        clone(srv.to_str().unwrap(), &b).unwrap();
        fs::write(b.join(name), "from b\n").unwrap();
        save(&b).unwrap();
        push(&b).unwrap();
        fs::write(a.join(name), "from a\n").unwrap();
        save(&a).unwrap();
        fetch(&a).unwrap();
        a
    }

    fn cut_short(a: &Path) {
        start(a, &a.join(".git").join(MARK), "2026-12-25", "laptop").unwrap();
        assert!(fs::read_to_string(a.join("Note.md")).unwrap().contains("<<<<<<<"));
    }

    fn read(path: PathBuf) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn a_long_name_keeps_both_versions() {
        let base = TempDir::new("git-long");
        let name = format!("{}.md", "\u{928}".repeat(80));
        let a = apart(&base, &name);
        let merged = merge(&a, "2026-12-25", "laptop").unwrap();
        assert_eq!(read(a.join(&name)), "from a\n");
        let [copy] = &merged.conflicts[..] else { panic!("{:?}", merged.conflicts) };
        assert_eq!(read(copy.clone()), "from b\n");
        assert!(copy.to_string_lossy().ends_with("\u{928} (conflict 2026-12-25 laptop).md"));
        fs::write(copy, "again").unwrap();
        assert!(fs::write(free_conflict_path(&a.join(&name), "2026-12-25", "laptop"), "").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_merge_that_fails_is_taken_back() {
        use std::os::unix::fs::PermissionsExt;
        let base = TempDir::new("git-refused");
        let a = apart(&base, "Note.md");
        let hook = a.join(".git/hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, "#!/bin/sh\necho no >&2\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(merge(&a, "2026-12-25", "laptop"), Err(Fail::Told("no".into())));
        assert_eq!(read(a.join("Note.md")), "from a\n");
        assert_eq!(run(&a, &["status", "--porcelain"]).unwrap(), "");
        fs::remove_file(hook).unwrap();
        assert_eq!(merge(&a, "2026-12-25", "laptop").unwrap().conflicts.len(), 1);
    }

    #[test]
    fn a_merge_cut_short_is_finished_by_the_next_sync() {
        let base = TempDir::new("git-killed");
        let a = apart(&base, "Note.md");
        cut_short(&a);
        let copy = a.join("Note (conflict 2026-12-25 laptop).md");
        assert_eq!(save(&a).unwrap(), std::slice::from_ref(&copy));
        assert_eq!((read(a.join("Note.md")), read(copy)), ("from a\n".into(), "from b\n".into()));
        assert!(!a.join(".git").join(MARK).exists());
        let merged = merge(&a, "2026-12-26", "laptop").unwrap();
        assert_eq!((merged.conflicts.len(), merged.ahead), (0, true));
        assert_eq!(push(&a), Ok(Pushed::Done));
    }

    #[test]
    fn what_was_written_after_a_kill_is_kept() {
        let base = TempDir::new("git-edited");
        let a = apart(&base, "Note.md");
        cut_short(&a);
        fs::write(a.join("Note.md"), "from both\n").unwrap();
        fs::write(a.join("New.md"), "new\n").unwrap();
        assert_eq!(save(&a).unwrap().len(), 1);
        assert_eq!((read(a.join("Note.md")), read(a.join("New.md"))), ("from both\n".into(), "new\n".into()));

        let base = TempDir::new("git-half-edited");
        let a = apart(&base, "Note.md");
        cut_short(&a);
        let half = read(a.join("Note.md")) + "typed since\n";
        fs::write(a.join("Note.md"), &half).unwrap();
        let copies = save(&a).unwrap();
        assert_eq!(read(a.join("Note.md")), "from a\n");
        assert_eq!(copies.iter().map(|copy| read(copy.clone())).collect::<Vec<_>>(), ["from b\n".to_string(), half]);
    }

    #[test]
    fn a_merge_of_the_user_is_left_alone() {
        let base = TempDir::new("git-theirs");
        let a = apart(&base, "Note.md");
        let mut args = signature(&a);
        args.extend(["merge", "-q", "--no-edit", "@{u}"]);
        call(&a, &args).unwrap();
        let before = read(a.join("Note.md"));
        assert_eq!(save(&a), Err(Fail::Odd(Odd::Merging)));
        assert_eq!(read(a.join("Note.md")), before);
    }
}
