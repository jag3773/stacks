//! Repository chores: `cargo xtask make-vault` writes a vault to measure and test with, `cargo xtask pdfium`
//! fetches the PDF library, `cargo xtask parabloom` the program that expands highlights, `cargo xtask licences` gathers the licences a package ships.

// These write into an empty folder or under `target`, never into a user's vault.
#![allow(clippy::disallowed_methods)]

mod download;
mod licences;
mod make_vault;
mod parabloom;
mod pdfium;

use licences::Of;

const USAGE: &str = "usage: cargo xtask make-vault [--notes 21000] [--refs 3000] [--seed 1] <empty folder>
       cargo xtask pdfium
       cargo xtask parabloom
       cargo xtask parabloom-source <folder>
       cargo xtask licences <folder>          of the app and stacks-sync, after `cargo xtask pdfium`
       cargo xtask licences --sync <folder>   of stacks-sync alone";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(why) = run(&args) {
        eprintln!("{why}");
        std::process::exit(2);
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args.split_first().map(|(name, rest)| (name.as_str(), rest)) {
        Some(("make-vault", rest)) => make_vault(rest),
        Some(("pdfium", [])) => pdfium::fetch(),
        Some(("parabloom", [])) => parabloom::fetch(),
        Some(("parabloom-source", [to])) => parabloom::source(to.as_ref()),
        Some(("licences", [only, to])) if only == "--sync" => licences::write(to.as_ref(), Of::Sync, "".as_ref()),
        Some(("licences", [to])) if !to.starts_with("--") => {
            licences::write(to.as_ref(), Of::App, &download::folder("pdfium")?)
        }
        _ => Err(USAGE.into()),
    }
}

fn make_vault(rest: &[String]) -> Result<(), String> {
    let mut plan = make_vault::Plan { notes: 21_000, refs: 3_000, seed: 1 };
    let mut dir = None;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let mut number = || rest.next().and_then(|n| n.parse::<u64>().ok()).ok_or(format!("{arg} needs a number"));
        match arg.as_str() {
            "--notes" => plan.notes = number()?,
            "--refs" => plan.refs = number()?,
            "--seed" => plan.seed = number()?,
            flag if flag.starts_with("--") => return Err(format!("{flag}: unknown option\n{USAGE}")),
            path => dir = Some(std::path::PathBuf::from(path)),
        }
    }
    let dir = dir.ok_or(USAGE)?;
    let files = make_vault::write(&dir, &plan).map_err(|e| format!("{}: {e}", dir.display()))?;
    println!("{files} files in {}", dir.display());
    Ok(())
}
