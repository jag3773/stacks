//! The command of the user's own that a returned PDF goes through before it is filed.

use logic::lang::tr;

use super::{TabletHost, invalid};
use crate::{
    js::{re, trim},
    traits::LibraryError,
};

const TIMEOUT_MS: u64 = 5 * 60_000;

pub(super) fn is_pdf(bytes: &[u8]) -> bool {
    bytes.len() > 5 && bytes.starts_with(b"%PDF-")
}

/// Runs the command on a copy of a PDF. It gives the PDF written at `{out}`, or at `{in}` by a command that
/// works in place. An error has what the command printed.
pub async fn run_pre_extraction(
    host: &dyn TabletHost,
    command: &str,
    bytes: &[u8],
    name: &str,
) -> Result<Vec<u8>, LibraryError> {
    let dir = host.temp_dir()?;
    let result = run_in(host, &dir, command, bytes, name).await;
    host.remove_dir(&dir);
    result
}

async fn run_in(
    host: &dyn TabletHost,
    dir: &str,
    command: &str,
    bytes: &[u8],
    name: &str,
) -> Result<Vec<u8>, LibraryError> {
    let plain = re!(r"[^\w.\-]+").replace_all(name, "_");
    // Never the name of the output.
    let input = if plain.is_empty() || plain.eq_ignore_ascii_case("out.pdf") { "in.pdf" } else { &plain };
    let (input, output) = (host.join(dir, input), host.join(dir, "out.pdf"));
    host.write_file(&input, bytes, None)?;
    let command = command.replace("{in}", &host.quote(&input)).replace("{out}", &host.quote(&output));
    let (code, log) = host.run(&command, TIMEOUT_MS).await?;
    if code != Some(0) {
        let failed = match code {
            None => tr("pre-extraction command timed out", "la commande avant extraction a pris trop de temps").into(),
            Some(code) => format!(
                "{} {code}",
                tr("pre-extraction command exited with", "la commande avant extraction a fini avec le code")
            ),
        };
        let log = trim(&log);
        let from = log.char_indices().rev().nth(299).map_or(0, |(at, _)| at);
        let log = if log.is_empty() { tr("(no output)", "(rien d'affiché)") } else { &log[from..] };
        return Err(invalid(format!("{failed}: {log}")));
    }
    let result = host.read_file(if host.stat(&output).is_some() { &output } else { &input })?;
    if is_pdf(&result) {
        return Ok(result);
    }
    let why = tr("pre-extraction command did not produce a PDF", "la commande avant extraction n'a pas donné de PDF");
    Err(invalid(why))
}
