//! The programs that a repository itself would have git run on this computer: its hooks, and the settings of its
//! own `config` that name a command. A clone brings none of them, but a vault received as an archive, with its `.git`
//! folder, can name anything. Looking for them runs none.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use super::{Fail, holds, run, told};

/// What a repository would run.
#[derive(Debug, Default, PartialEq)]
pub struct Orders {
    /// One line for each: a hook, or a setting and its value.
    pub list: Vec<String>,
    /// Changes when one of them does, and from one vault to another.
    pub fingerprint: String,
}

/// What git would run for the repository at `root` because the repository says so, not the user's own settings.
pub fn orders(root: &Path) -> Result<Orders, Fail> {
    let mut found = Orders::default();
    if !holds(root, &["rev-parse", "--absolute-git-dir"])? {
        return Ok(found);
    }
    let mut hash = Sha256::new();
    let mut seen = HashSet::new();
    let mut waiting = vec![root.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        if !seen.insert(std::fs::canonicalize(&dir).map_err(told)?) {
            continue;
        }
        match look(&dir, root, &mut hash) {
            Ok((lines, more)) => {
                found.list.extend(lines);
                waiting.extend(more);
            }
            Err(why) if dir == root => return Err(why),
            // It cannot be told what this one runs: the user decides.
            Err(_) => found.list.push(dir.display().to_string()),
        }
    }
    hash.update(std::fs::canonicalize(root).map_err(told)?.as_os_str().as_encoded_bytes());
    found.list.iter().for_each(|line| hash.update(format!("\0{line}")));
    found.fingerprint = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(found)
}

/// What the repository at `dir` runs, and the others it leads to: those inside it, those it sends to.
fn look(dir: &Path, root: &Path, hash: &mut Sha256) -> Result<(Vec<String>, Vec<PathBuf>), Fail> {
    let (mut list, mut more) = (Vec::new(), Vec::new());
    let settings = settings(dir)?;
    for (key, value) in &settings {
        if names_a_command(key, value) {
            list.push(format!("{key} = {value}"));
        }
        // A server that is a folder of this computer runs hooks of its own when it is sent something.
        if key.starts_with("remote.") && (key.ends_with(".url") || key.ends_with(".pushurl")) {
            more.extend(repository(dir.join(value.strip_prefix("file://").unwrap_or(value))));
        }
    }
    let elsewhere = settings.iter().any(|(key, _)| key == "core.hookspath");
    for hook in hooks(dir, elsewhere)? {
        hash.update(std::fs::read(&hook).map_err(told)?);
        list.push(hook.strip_prefix(root).unwrap_or(&hook).display().to_string());
    }
    // git looks at what changed in each repository inside this one. Listing them would start the monitor.
    let inside = run(dir, &["-c", "core.fsmonitor=false", "ls-files", "-s", "-z"])?;
    let links = inside.split('\0').filter(|entry| entry.starts_with("160000 "));
    more.extend(links.filter_map(|entry| repository(dir.join(entry.split_once('\t')?.1))));
    Ok((list, more))
}

/// `dir`, if it is a repository: with its files, or bare.
fn repository(dir: PathBuf) -> Option<PathBuf> {
    (dir.join(".git").exists() || dir.join("HEAD").is_file()).then_some(dir)
}

/// The settings that the repository brings, with the files they include: (name, value).
fn settings(dir: &Path) -> Result<Vec<(String, String)>, Fail> {
    let read = |of: &str| -> Result<Vec<(String, String)>, Fail> {
        let out = run(dir, &["config", of, "--includes", "--null", "--list"])?;
        let entries = out.split('\0').filter(|entry| !entry.is_empty());
        Ok(entries.map(|entry| entry.split_once('\n').unwrap_or((entry, "true"))).map(own).collect())
    };
    let mut all = read("--local")?;
    if all.iter().any(|(key, _)| key == "extensions.worktreeconfig") {
        all.extend(read("--worktree")?);
    }
    Ok(all)
}

fn own((key, value): (&str, &str)) -> (String, String) {
    (key.to_string(), value.to_string())
}

/// The setting `key` (as git lists it: section and name in small letters) makes git start `value`, or allows it to.
fn names_a_command(key: &str, value: &str) -> bool {
    let section = key.split('.').next().unwrap_or_default();
    let name = key.rsplit('.').next().unwrap_or_default();
    let switch = ["true", "false", "yes", "no", "on", "off", "1", "0", ""];
    match section {
        // A plain yes or no is git's own monitor.
        "core" if name == "fsmonitor" => !switch.contains(&value.to_lowercase().as_str()),
        "core" => ["hookspath", "sshcommand", "gitproxy", "askpass", "editor", "alternaterefscommand"].contains(&name),
        "gpg" => ["program", "defaultkeycommand"].contains(&name),
        "filter" => ["clean", "smudge", "process"].contains(&name),
        "merge" => name == "driver",
        "diff" => ["external", "command", "textconv"].contains(&name),
        "credential" => name == "helper",
        "remote" => ["uploadpack", "receivepack", "vcs"].contains(&name),
        "gc" => name == "recentobjectshook",
        "hook" => name == "command",
        // What lets an address be a command, or sends to another address than the one shown.
        "protocol" => name == "allow",
        "url" => ["insteadof", "pushinsteadof"].contains(&name),
        // Its file may be a note's neighbour, that a sync changes.
        "include" | "includeif" => name == "path",
        _ => false,
    }
}

/// The hooks that git would run: not the samples it puts there, nor what may not be run. `elsewhere`: the repository
/// says where they are. The user may say so too, for all repositories: those hooks are the user's own.
fn hooks(dir: &Path, elsewhere: bool) -> Result<Vec<PathBuf>, Fail> {
    let place = match elsewhere {
        true => dir.join(run(dir, &["rev-parse", "--git-path", "hooks"])?),
        false => dir.join(run(dir, &["rev-parse", "--git-common-dir"])?).join("hooks"),
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(place)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_none_or(|e| e != "sample") && runs(path))
        .collect();
    found.sort();
    Ok(found)
}

fn runs(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else { return false };
    #[cfg(unix)]
    let allowed = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let allowed = true;
    meta.is_file() && allowed
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{git::call, scratch::TempDir};

    fn repo(dir: &Path, more: &[&str]) {
        fs::create_dir_all(dir).unwrap();
        run(dir, &[&["init", "-q", "-b", "main"], more].concat()).unwrap();
    }

    #[test]
    fn a_plain_repository_runs_nothing() {
        let base = TempDir::new("orders-none");
        assert_eq!(orders(&base), Ok(Orders::default()), "not a repository yet");
        repo(&base.join("srv.git"), &["--bare"]);
        let vault = base.join("v");
        repo(&vault, &[]);
        for (key, value) in [
            ("remote.origin.url", base.join("srv.git").to_str().unwrap()),
            ("core.fsmonitor", "true"),
            ("core.autocrlf", "input"),
            ("user.email", "a@example.org"),
        ] {
            run(&vault, &["config", key, value]).unwrap();
        }
        assert_eq!(orders(&vault).unwrap().list, [""; 0]);
    }

    #[test]
    fn a_setting_that_names_a_command_is_told() {
        let base = TempDir::new("orders-settings");
        repo(&base, &[]);
        let given = [
            ("core.fsmonitor", "a; false"),
            ("core.hooksPath", ".hooks"),
            ("core.sshCommand", "b"),
            ("gpg.program", "c"),
            ("gpg.ssh.program", "d"),
            ("filter.X.y.clean", "e"),
            ("merge.x.driver", "f"),
            ("credential.https://example.org.helper", "!g"),
            ("remote.origin.uploadpack", "h"),
            ("protocol.ext.allow", "always"),
        ];
        for (key, value) in given {
            run(&base, &["config", key, value]).unwrap();
        }
        // They are only looked at.
        run(&base, &["config", "core.fsmonitor", &format!("touch {}; false", base.join("ran").display())]).unwrap();
        // One more, in a file that the settings include.
        fs::write(base.join("more"), "[diff]\n\texternal = i\n").unwrap();
        run(&base, &["config", "include.path", "../more"]).unwrap();
        let list = orders(&base).unwrap().list;
        assert_eq!(list.len(), given.len() + 2, "{list:?}");
        assert!(!base.join("ran").exists());
        assert!(list.contains(&"filter.X.y.clean = e".to_string()) && list.contains(&"diff.external = i".to_string()));
    }

    /// The hooks of the vault, those of a repository inside it, and those of a server that is a folder of this computer.
    #[cfg(unix)]
    #[test]
    fn hooks_are_told_and_a_changed_one_is_another() {
        let base = TempDir::new("orders-hooks");
        let (vault, inner, server) = (base.join("v"), base.join("v/inner"), base.join("srv.git"));
        repo(&server, &["--bare"]);
        repo(&vault, &[]);
        repo(&inner, &[]);
        fs::write(inner.join("n.md"), "n").unwrap();
        for dir in [&inner, &vault] {
            run(dir, &["add", "-A"]).unwrap();
            let who = ["-c", "user.name=x", "-c", "user.email=x@example.org", "commit", "-qm", "x"];
            assert!(call(dir, &who).unwrap().status.success());
        }
        run(&vault, &["add", "-A"]).unwrap();
        run(&vault, &["config", "remote.origin.url", server.to_str().unwrap()]).unwrap();
        let hook = |dir: PathBuf, name: &str, text: &str, mode: u32| {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(name), text).unwrap();
            let mode = std::os::unix::fs::PermissionsExt::from_mode(mode);
            fs::set_permissions(dir.join(name), mode).unwrap();
        };
        hook(vault.join(".git/hooks"), "pre-commit", "#!/bin/sh\n", 0o755);
        hook(vault.join(".git/hooks"), "pre-push.sample", "#!/bin/sh\n", 0o755);
        hook(vault.join(".git/hooks"), "commit-msg", "#!/bin/sh\n", 0o644);
        hook(inner.join(".git/hooks"), "post-commit", "#!/bin/sh\n", 0o755);
        hook(server.join("hooks"), "post-receive", "#!/bin/sh\n", 0o755);
        let first = orders(&vault).unwrap();
        let names: HashSet<&str> = first.list.iter().map(|line| line.rsplit('/').next().unwrap()).collect();
        assert_eq!(names, HashSet::from(["pre-commit", "post-commit", "post-receive"]), "{:?}", first.list);
        hook(vault.join(".git/hooks"), "pre-commit", "#!/bin/sh\necho\n", 0o755);
        let second = orders(&vault).unwrap();
        assert_eq!(second.list, first.list);
        assert_ne!(second.fingerprint, first.fingerprint);
        // Hooks that the repository puts among the notes, where a sync brings them.
        hook(vault.join(".hooks"), "pre-merge-commit", "#!/bin/sh\n", 0o755);
        run(&vault, &["config", "core.hooksPath", ".hooks"]).unwrap();
        let third = orders(&vault).unwrap().list;
        assert!(third.iter().any(|line| line.ends_with("pre-merge-commit")), "{third:?}");
    }
}
