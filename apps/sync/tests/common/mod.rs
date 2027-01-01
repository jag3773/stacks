//! Devices of a vault, each with a home of its own, and the program run on them.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

/// Far more than it takes: a busy machine must not fail the tests.
pub const PATIENCE: Duration = Duration::from_secs(60);

pub struct Device {
    pub home: PathBuf,
    pub notes: PathBuf,
}

/// Where the program keeps what is its own, in a home: its settings, and what it can make again.
pub const OWN: [&str; 2] =
    if cfg!(target_os = "macos") { ["Library/Application Support", "Library/Caches"] } else { [".config", ".cache"] };

impl Device {
    pub fn new(dir: &Path, name: &str) -> Device {
        let (home, notes) = (dir.join(name), dir.join(name).join("My Notes"));
        fs::create_dir_all(&notes).unwrap();
        Device { home, notes }
    }

    pub fn command(&self, command: &str, options: &[&str]) -> Command {
        let mut run = Command::new(env!("CARGO_BIN_EXE_stacks-sync"));
        run.arg(command).arg(&self.notes).args(options).env_clear().env("HOME", &self.home).env("LANG", "C");
        // The program is built for the tests, and would stay out of any home but for this.
        run.env("STACKS_TEST_ENV_FOLDERS", "1");
        run.stdin(Stdio::null());
        run
    }

    pub fn run(&self, command: &str, options: &[&str]) -> Output {
        self.command(command, options).output().unwrap()
    }

    /// Runs a command that must succeed, and answers what it printed.
    pub fn ok(&self, command: &str, options: &[&str]) -> String {
        let done = self.run(command, options);
        assert!(done.status.success(), "{command}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap()
    }

    /// Runs a command that must fail, and answers why it said it did.
    pub fn fails(&self, command: &str, options: &[&str]) -> String {
        let done = self.run(command, options);
        assert!(!done.status.success(), "{command} succeeded");
        String::from_utf8(done.stderr).unwrap()
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.notes.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.notes.join(name)).ok()
    }
}

/// A process killed at the end of its test, whatever happened.
pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

pub fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        sleep(Duration::from_millis(50));
    }
}

/// Two devices of one vault, paired as two people would: one reads the code aloud, and compares the numbers.
pub fn pair(dir: &Path) -> (Device, Device) {
    let (desk, server) = (Device::new(dir, "desk"), Device::new(dir, "server"));
    let bucket = dir.join("bucket");
    fs::create_dir(&bucket).unwrap();
    desk.write("Daily/today.md", "first\n");
    desk.ok("init", &["--folder-bucket", bucket.to_str().unwrap(), "--name", "desk", "--key-file"]);
    desk.ok("once", &[]);
    join(&desk, &server, "server");
    (desk, server)
}

pub fn join(host: &Device, guest: &Device, name: &str) {
    let invite =
        host.command("invite", &[]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut invite = Running(invite.unwrap());
    let mut code = String::new();
    BufReader::new(invite.0.stdout.take().unwrap()).read_line(&mut code).unwrap();
    let mut joining = guest.command("join", &["--name", name, "--key-file"]);
    let mut joining = Running(joining.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap());
    joining.0.stdin.take().unwrap().write_all(code.as_bytes()).unwrap();
    let mut number = String::new();
    BufReader::new(joining.0.stdout.as_mut().unwrap()).read_line(&mut number).unwrap();
    let number = number.trim().strip_prefix("This device shows ").unwrap().to_owned();
    // Closed after that line: the program has more to say, and goes on all the same.
    let same = BufReader::new(invite.0.stderr.take().unwrap()).lines().map(Result::unwrap).find(|line| *line == number);
    assert_eq!(same, Some(number), "the two screens show the same number");
    invite.0.stdin.take().unwrap().write_all(b"y\n").unwrap();
    assert!(joining.0.wait().unwrap().success());
    assert!(invite.0.wait().unwrap().success());
}

/// `run`, until it is dropped.
pub fn start(device: &Device) -> Running {
    Running(device.command("run", &[]).stdout(Stdio::null()).spawn().unwrap())
}
