//! A secret typed in a terminal without being shown: what is on the screen stays in its history, and in any recording.

use std::{
    io::{self, BufRead, IsTerminal, Read},
    process::Command,
};

/// A line of the standard input, without its end. In a terminal, what is typed is not shown; if that cannot be, `warn` is
/// called first.
pub fn hidden_line(warn: impl FnOnce()) -> io::Result<String> {
    let mut stdin = io::stdin().lock();
    if !stdin.is_terminal() {
        let mut line = String::new();
        stdin.read_line(&mut line)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
    }
    // One key at a time, Ctrl+C among them: the terminal must be put back before the program ends.
    let Some(_hidden) = Hidden::start() else {
        warn();
        let mut line = String::new();
        stdin.read_line(&mut line)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
    };
    typed(stdin.bytes())
}

fn typed(keys: impl Iterator<Item = io::Result<u8>>) -> io::Result<String> {
    let mut line = Vec::new();
    for key in keys {
        match key? {
            b'\r' | b'\n' | 4 => break,
            3 => return Err(io::ErrorKind::Interrupted.into()),
            8 | 127 => {
                // The whole character, if it takes several bytes.
                while line.pop().is_some_and(|byte| byte & 0xc0 == 0x80) {}
            }
            // Ctrl+U.
            21 => line.clear(),
            byte => line.push(byte),
        }
    }
    String::from_utf8(line).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// The terminal shows nothing until this is dropped.
struct Hidden(String);

impl Hidden {
    fn start() -> Option<Hidden> {
        let before = Command::new("stty").arg("-g").stdin(std::process::Stdio::inherit()).output().ok()?;
        let before = String::from_utf8(before.stdout).ok().filter(|_| before.status.success())?;
        let hidden = Hidden(before.trim().to_owned());
        stty(&["-echo", "-icanon", "-isig", "min", "1", "time", "0"]).then_some(hidden)
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        stty(&[&self.0]);
        eprintln!();
    }
}

fn stty(args: &[&str]) -> bool {
    Command::new("stty").args(args).status().is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> io::Result<String> {
        typed(text.bytes().map(Ok))
    }

    #[test]
    fn a_line_is_typed_and_corrected() {
        assert_eq!(keys("secret\rnot this").unwrap(), "secret");
        assert_eq!(keys("sexé\u{7f}\u{7f}cret\n").unwrap(), "secret");
        assert_eq!(keys("\u{7f}wrong\u{15}right\n").unwrap(), "right");
        assert_eq!(keys("sec\u{3}").unwrap_err().kind(), io::ErrorKind::Interrupted);
    }
}
