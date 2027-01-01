//! The command line, read. The options that choose files keep their order: the last one that fits a file decides, as in
//! the list they are added to.

use std::{collections::BTreeMap, ffi::OsString};

use logic::{lang::tr, sync::filter::Rules};

/// What a command takes: how many words that are no option, the folder among them, its options, and whether those that
/// choose files are some of them.
type Takes = (usize, &'static [&'static str], bool);

/// Nothing is ignored: an option that does nothing here was meant to do something. `None`: no such command.
fn takes(command: &str) -> Option<Takes> {
    const PLACE: [&str; 9] =
        ["endpoint", "bucket", "region", "folder-bucket", "allow-classical", "name", "key-file", "yes", "device"];
    Some(match command {
        "init" => (1, &PLACE[..7], true),
        "join" => (2, &PLACE[..7], true),
        "reconnect" => (1, &PLACE[..5], false),
        "leave" | "invite" => (1, &["yes"], false),
        "remove-device" => (1, &["device"], false),
        "run" => (1, &[], true),
        "once" => (1, &["confirm-deletions"], true),
        "rules" => (1, &["reset"], true),
        "devices" | "status" => (1, &[], false),
        _ => return None,
    })
}

/// Options followed by a value.
const VALUED: [&str; 6] = ["endpoint", "bucket", "region", "folder-bucket", "name", "device"];
/// Options alone.
const ALONE: [&str; 6] = ["key-file", "allow-classical", "no-default-excludes", "confirm-deletions", "yes", "reset"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub command: String,
    /// What is no option: the folder, then what the command takes.
    pub plain: Vec<OsString>,
    values: BTreeMap<&'static str, String>,
    alone: Vec<&'static str>,
    /// The lines of the options that choose files, in order.
    pub rules: Vec<String>,
}

impl Args {
    pub fn read(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
        let mut read = Args::default();
        let mut args = args.into_iter();
        let mut only_plain = false;
        while let Some(arg) = args.next() {
            let text = arg.to_str().unwrap_or_default();
            let Some(option) = text.strip_prefix("--").filter(|_| !only_plain) else {
                match read.command.is_empty() {
                    true => read.command = text.to_owned(),
                    false => read.plain.push(arg),
                }
                continue;
            };
            if option.is_empty() {
                only_plain = true;
                continue;
            }
            let (name, given) = match option.split_once('=') {
                Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
                None => (option.to_owned(), None),
            };
            if let Some(name) = ALONE.iter().find(|n| **n == name) {
                if given.is_some() {
                    return Err(format!("--{name}: {}", tr("takes no value", "ne prend pas de valeur")));
                }
                read.alone.push(name);
                continue;
            }
            let missing = || format!("--{name}: {}", tr("a value is missing", "il manque une valeur"));
            let mut value = || given.clone().or_else(|| args.next()?.into_string().ok()).ok_or_else(missing);
            if let Some(line) = rule(&name) {
                let value = Some(value()?).filter(|v| !v.trim().is_empty()).ok_or_else(missing)?;
                read.rules.push(line(&value));
            } else if let Some(known) = VALUED.iter().find(|n| **n == name) {
                read.values.insert(known, value()?);
            } else {
                return Err(format!("--{name}: {}", tr("unknown option", "option inconnue")));
            }
        }
        read.check()?;
        // Said here, with the option just typed, rather than by the first pass.
        Rules::parse(&read.rules).map_err(|e| e.to_string())?;
        Ok(read)
    }

    fn check(&self) -> Result<(), String> {
        let Some((words, options, files)) = takes(&self.command) else { return Ok(()) };
        if let Some(word) = self.plain.get(words) {
            let why = tr(
                "one word too many. A pattern goes between quotes, or the shell replaces it: '*.psd'",
                "un mot de trop. Un motif se met entre guillemets, sinon le shell le remplace : '*.psd'",
            );
            return Err(format!("{}: {why}", word.to_string_lossy()));
        }
        let own = |name: &&str| options.contains(name) || files && *name == "no-default-excludes";
        let odd = self.values.keys().chain(&self.alone).copied().find(|name| !own(name));
        let odd = odd.map(|name| format!("--{name}")).or_else(|| {
            let choosing = !files && !self.rules.is_empty();
            choosing.then(|| tr("the options that choose files", "les options qui choisissent les fichiers").to_owned())
        });
        match odd {
            Some(odd) => Err(format!("{odd}: {} {}", tr("not for the command", "pas pour la commande"), self.command)),
            None => Ok(()),
        }
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn has(&self, name: &str) -> bool {
        self.alone.contains(&name)
    }

    /// The rules to start with, then those of this line. Only the default ones can be taken away by an option: the
    /// user's own may keep a file private.
    pub fn rules_after(&self, mut rules: Vec<String>) -> Vec<String> {
        if self.has("no-default-excludes") {
            let defaults = Rules::defaults();
            rules.retain(|line| !defaults.contains(line));
        }
        rules.extend(self.rules.iter().cloned());
        rules
    }
}

/// The line an option stands for.
fn rule(option: &str) -> Option<fn(&str) -> String> {
    Some(match option {
        "exclude" => |v| Rules::leaving_out(v),
        "include" => |v| format!("!{v}"),
        "exclude-type" => |v| kind(v),
        "include-type" => |v| format!("!{}", kind(v)),
        "max-size" => |v| format!("larger:{v}"),
        _ => return None,
    })
}

/// A kind of file by its name (`pdf`, `media`), or an extension written as one (`.mp4`).
fn kind(value: &str) -> String {
    match value.strip_prefix('.') {
        Some(extension) => format!("ext:{extension}"),
        None => format!("type:{value}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Args, String> {
        Args::read(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn options_that_choose_files_keep_their_order() {
        let args = read(
            "run /notes --exclude Old/ --include=Old/keep.md --exclude-type .mp4 --include-type pdf --max-size 50MB",
        );
        let args = args.unwrap();
        assert_eq!(args.rules, ["Old/", "!Old/keep.md", "ext:mp4", "!type:pdf", "larger:50MB"]);
        assert_eq!((args.command.as_str(), args.plain.as_slice()), ("run", &[OsString::from("/notes")][..]));
        assert_eq!(args.rules_after(vec![".git".into()])[0], ".git");
        let mine = vec![".git".into(), "Private/".into()];
        assert_eq!(read("run --no-default-excludes").unwrap().rules_after(mine), ["Private/"]);
        assert_eq!(read("run --exclude #1/ --exclude !x --include !y").unwrap().rules, ["\\#1/", "\\!x", "!!y"]);
    }

    #[test]
    fn what_is_not_understood_is_said() {
        for bad in ["run --nope", "run --bucket", "run --yes=1", "run --exclude-type song", "run --max-size big"] {
            assert!(read(bad).is_err(), "{bad}");
        }
        for odd in ["rules /notes --exclude a.psd b.psd", "run --confirm-deletions", "status --exclude a", "once --yes"]
        {
            assert!(read(odd).is_err(), "{odd}");
        }
        assert!(read("run --exclude=").is_err());
        assert_eq!(read("run -- --odd").unwrap().plain, ["--odd"]);
    }
}
