#![allow(clippy::disallowed_methods)]

pub mod atomic;
pub mod backup;
pub mod clock;
pub mod companion;
pub mod config;
pub mod export;
pub mod figure;
pub mod fonts;
pub mod git;
pub mod http;
pub mod link;
pub mod locale;
pub mod lock;
pub mod obsidian;
pub mod pdf;
pub mod prompt;
pub mod real;
#[cfg(any(test, feature = "testing"))]
pub mod scratch;
pub mod secrets;
pub mod shell;
pub mod shortcut;
pub mod signal;
pub mod svg;
pub mod temp;
pub mod terminal;
pub mod transfer;
pub mod update;

use std::{ffi::OsStr, process::Command};

#[cfg(target_os = "linux")]
pub fn skip_absent_nvidia_driver() {
    let has_nvidia = std::fs::read_dir("/sys/bus/pci/devices").is_ok_and(|devices| {
        devices.flatten().any(|d| std::fs::read_to_string(d.path().join("vendor")).is_ok_and(|v| v.trim() == "0x10de"))
    });
    if !has_nvidia && std::env::var_os("VK_LOADER_DRIVERS_DISABLE").is_none() {
        unsafe { std::env::set_var("VK_LOADER_DRIVERS_DISABLE", "*nvidia*") };
    }
}
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}
