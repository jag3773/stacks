//! `stacks-sync`: the sync of the app for a computer with no window. It reads the command line, asks and tells; what it
//! does is all in `replica`.

/// Says something to whoever listens, and goes on if nobody does any more: a pipe that closes must not end a pairing or
/// a sync half done, as `println` would.
macro_rules! say {
    ($($text:tt)*) => {{
        use std::io::Write as _;
        writeln!(std::io::stdout(), $($text)*).ok();
    }};
}

/// The same, on the error output.
macro_rules! tell {
    ($($text:tt)*) => {{
        use std::io::Write as _;
        writeln!(std::io::stderr(), $($text)*).ok();
    }};
}

mod args;
mod devices;
mod start;
mod work;

use std::{ffi::OsString, path::PathBuf, process::ExitCode};

use logic::lang::{self, tr};
use replica::settings::Settings;
use sync::SyncError;

use args::Args;

const HELP: &str = include_str!("help.txt");

fn main() -> ExitCode {
    lang::speak(platform::locale::system_is_french());
    match run(std::env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            tell!("stacks-sync: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let args: Vec<OsString> = args.into_iter().collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        say!("stacks-sync {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let args = Args::read(args)?;
    let told = match args.command.as_str() {
        "init" => start::init(&args),
        "join" => start::join(&args),
        "reconnect" => start::reconnect(&args),
        "leave" => start::leave(&args),
        "invite" => devices::invite(&args),
        "devices" => devices::list(&args),
        "remove-device" => devices::remove(&args),
        "run" => work::run(&args),
        "once" => work::once(&args),
        "status" => work::status(&args),
        "rules" => work::rules(&args),
        other => {
            let unknown = tr("unknown command; see --help", "commande inconnue ; voir --help");
            Err(format!("{other}: {unknown}"))
        }
    };
    told.map_err(|e| e.to_string())
}

/// What each command answers when it fails: a text for the user.
type Done = Result<(), String>;

fn folder(args: &Args) -> Result<PathBuf, String> {
    let missing = || tr("which folder? See --help", "quel dossier ? Voir --help").to_owned();
    args.plain.first().map(PathBuf::from).ok_or_else(missing)
}

fn settings(args: &Args) -> Result<Settings, String> {
    let root = folder(args)?;
    let none = || {
        let text = tr("is not synced: see init and join", "n'est pas synchronisé : voir init et join");
        format!("{} {text}", root.display())
    };
    Settings::load(&root).map_err(text)?.ok_or_else(none)
}

fn text(e: SyncError) -> String {
    e.to_string()
}

/// A name another device chose, for a terminal: it may hold what makes one do something else than show it.
fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).collect()
}
