use std::{
    collections::HashSet,
    env,
    ffi::OsStr,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

const KEPT: usize = 4 << 20;
const TAIL: Duration = Duration::from_secs(2);

fn folders() -> Vec<PathBuf> {
    let ours = crate::companion::parabloom().and_then(|file| Some(file.parent()?.to_path_buf()));
    let mut all: Vec<PathBuf> = ours.into_iter().collect();
    all.extend(env::var_os("PATH").iter().flat_map(env::split_paths));
    if let Some(home) = crate::config::home() {
        all.extend([".cargo/bin", ".local/bin", "bin"].map(|folder| home.join(folder)));
    }
    if cfg!(unix) {
        all.extend(["/opt/homebrew/bin", "/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin"].map(PathBuf::from));
    }
    let mut seen = HashSet::new();
    all.retain(|folder| folder.is_absolute() && seen.insert(folder.clone()));
    all
}

pub fn run(command: &str, dir: &Path, timeout: Duration) -> io::Result<(Option<i32>, String)> {
    let mut shell = shell(command);
    if let Ok(path) = env::join_paths(folders()) {
        shell.env("PATH", path);
    }
    shell.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut shell, 0);
    let end = Instant::now() + timeout;
    let mut child = shell.spawn()?;
    let (over, tail) = mpsc::channel();
    let out = follow(child.stdout.take(), over.clone());
    let err = follow(child.stderr.take(), over);
    let mut pause = Duration::from_millis(1);
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status.code().unwrap_or(1));
        }
        if Instant::now() >= end {
            kill(&mut child);
            break None;
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    };
    let last = Instant::now() + TAIL;
    for _ in 0..2 {
        tail.recv_timeout(last.saturating_duration_since(Instant::now())).ok();
    }
    let text = |kept: Arc<Mutex<Vec<u8>>>| {
        String::from_utf8_lossy(&kept.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    };
    Ok((code, text(out) + &text(err)))
}

pub fn quote(path: &str) -> String {
    if cfg!(windows) {
        format!("\"{}\"", path.replace('"', "\"\""))
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut shell = crate::command("/bin/sh");
    shell.args(["-c", command]);
    shell
}

#[cfg(windows)]
fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut shell = crate::command("cmd.exe");
    shell.args(["/d", "/s", "/c"]).raw_arg(format!("\"{command}\""));
    shell
}

fn follow(pipe: Option<impl Read + Send + 'static>, over: mpsc::Sender<()>) -> Arc<Mutex<Vec<u8>>> {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let text = kept.clone();
    thread::spawn(move || {
        let (mut pipe, mut piece) = (pipe, [0; 8192]);
        while let Some(n) = pipe.as_mut().and_then(|pipe| pipe.read(&mut piece).ok()).filter(|n| *n > 0) {
            let mut text = text.lock().unwrap_or_else(PoisonError::into_inner);
            let room = KEPT - text.len();
            text.extend_from_slice(&piece[..n.min(room)]);
        }
        over.send(()).ok();
    });
    kept
}

fn kill(child: &mut Child) {
    let id = child.id();
    let quiet = |program: &str, args: &[&OsStr]| {
        crate::command(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()
    };
    if cfg!(windows) {
        let id = id.to_string();
        quiet("taskkill", &["/T", "/F", "/PID", &id].map(OsStr::new)).ok();
    } else {
        quiet("/bin/sh", &["-c", &format!("kill -KILL -{id}")].map(OsStr::new)).ok();
    }
    child.kill().ok();
    child.wait().ok();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    fn here(command: &str) -> (Option<i32>, String) {
        run(command, Path::new("/"), LONG).unwrap()
    }

    #[test]
    fn a_command_gives_its_code_and_all_it_printed() {
        assert_eq!(here("echo out; echo err >&2; exit 3"), (Some(3), "out\nerr\n".into()));
        assert_eq!(here("pwd"), (Some(0), "/\n".into()));
        assert_eq!(here("cat"), (Some(0), String::new()), "nothing to read, and no wait for it");
        assert_eq!(here("kill -KILL $$").0, Some(1), "ended by a signal is a failure, not a timeout");
        assert_eq!(here("no-such-program-here").0, Some(127));
        assert!(run("true", Path::new("/no/such/folder"), LONG).is_err());
    }

    #[test]
    fn programs_are_found_where_the_user_puts_them() {
        let folders = folders();
        let home = crate::config::home().unwrap();
        for folder in [home.join(".cargo/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()] {
            assert_eq!(folders.iter().filter(|known| **known == folder).count(), 1, "{folder:?} in {folders:?}");
        }
        assert!(folders.iter().all(|folder| folder.is_absolute()));
        let seen = here("printf %s \"$PATH\"").1;
        assert_eq!(env::split_paths(&seen).collect::<Vec<_>>(), folders);
    }

    #[test]
    fn a_long_output_does_not_stop_the_command() {
        let (code, text) = here("head -c 6000000 /dev/zero | tr '\\0' a; exit 4");
        assert_eq!((code, text.len()), (Some(4), KEPT));
    }

    #[test]
    fn a_command_too_long_is_killed_with_what_it_started() {
        let dir = crate::scratch::TempDir::new("shell");
        let start = Instant::now();
        let slow = "echo before; (sleep 1; echo late > late) & sleep 30";
        assert_eq!(run(slow, &dir, Duration::from_millis(300)).unwrap(), (None, "before\n".into()));
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(1200));
        assert!(!dir.join("late").exists(), "a program it started went on");
    }

    #[test]
    fn a_program_left_running_does_not_hold_the_answer() {
        let start = Instant::now();
        assert_eq!(here("echo done; sleep 15 &"), (Some(0), "done\n".into()));
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_quoted_path_is_one_word_whatever_it_holds() {
        for path in ["a b.pdf", "it's $(touch pwned) `x`.pdf", "-n", "a\nb", "\"quoted\" \\ *"] {
            assert_eq!(here(&format!("printf %s {}", quote(path))).1, path);
        }
        assert_eq!(quote("it's"), r"'it'\''s'");
    }
}
