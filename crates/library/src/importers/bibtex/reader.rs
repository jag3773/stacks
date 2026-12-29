//! Reading the pieces of a `.bib` file: words, groups, quotes, and values with their macros.

use std::collections::HashMap;

use logic::lang::tr;

use super::{MONTHS, entries::Entry};
use crate::{
    importers::record::{Diagnostic, fill},
    js::is_space,
};

/// The text macros may add to one file. A macro made of two of another, thirty times over, would fill the
/// memory.
const MOST_MACRO_TEXT: usize = 64 << 20;

/// A `.bib` text read from its start, with the macros defined so far.
pub struct Reader<'a> {
    pub s: &'a str,
    pub at: usize,
    /// Where each line starts.
    lines: Vec<usize>,
    pub macros: HashMap<String, String>,
    macro_text: usize,
    pub entries: Vec<Entry>,
    pub diagnostics: Vec<Diagnostic>,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Reader<'a> {
        let bytes = text.as_bytes();
        // A `\r` alone ends a line too, as old Macs wrote them.
        let ends_line = |i: &usize| bytes[*i] == b'\n' || bytes[*i] == b'\r' && bytes.get(i + 1) != Some(&b'\n');
        let lines = std::iter::once(0).chain((0..bytes.len()).filter(ends_line).map(|i| i + 1)).collect();
        let macros = MONTHS.iter().map(|month| (month[..3].to_lowercase(), month.to_string())).collect();
        Reader { s: text, at: 0, lines, macros, macro_text: 0, entries: Vec::new(), diagnostics: Vec::new() }
    }

    pub fn rest(&self) -> &'a str {
        &self.s[self.at..]
    }

    /// The next byte. Everything BibTeX gives a meaning to is ASCII.
    pub fn byte(&self) -> Option<u8> {
        self.s.as_bytes().get(self.at).copied()
    }

    pub fn take(&mut self, byte: u8) -> bool {
        let there = self.byte() == Some(byte);
        self.at += usize::from(there);
        there
    }

    pub fn line(&self, at: usize) -> usize {
        self.lines.partition_point(|start| *start <= at)
    }

    pub fn skip_space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches(is_space).len();
    }

    /// A name, a key or a bare value: everything up to a space or a delimiter.
    pub fn word(&mut self) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c| is_space(c) || ",#{}()\"=".contains(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    /// `name =`; nothing is read when it is not there.
    pub fn name(&mut self) -> Option<String> {
        let start = self.at;
        let name = self.word();
        self.skip_space();
        if !name.is_empty() && self.take(b'=') {
            return Some(name.to_lowercase());
        }
        self.at = start;
        None
    }

    /// A line that starts an entry begins after the line end at `at`.
    pub fn entry_after(&self, at: usize) -> bool {
        let blank = |s: &'a str| s.trim_start_matches([' ', '\t']);
        let Some(line) = self.s.get(at + 1..) else { return false };
        let Some(kind) = blank(line).strip_prefix('@') else { return false };
        let after = kind.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        after.len() < kind.len() && blank(after).starts_with(['{', '('])
    }

    /// The inside of the `{group}` or `"quote"` at the reader. It is not closed when an entry starts first.
    pub fn delimited(&mut self) -> Result<&'a str, String> {
        let bytes = self.s.as_bytes();
        let start = self.at;
        let quoted = self.byte() == Some(b'"');
        let mut depth = i64::from(!quoted);
        let mut at = start + 1;
        while let Some(b) = bytes.get(at) {
            match b {
                // What is escaped is not a delimiter; a line end after `\` still ends its line.
                b'\\' if !matches!(bytes.get(at + 1), Some(b'\n' | b'\r')) => at += 1,
                b'{' => depth += 1,
                b'}' => depth -= 1,
                b'\n' | b'\r' if self.entry_after(at) => break,
                _ => {}
            }
            if if quoted { *b == b'"' && depth <= 0 } else { depth == 0 } {
                self.at = at + 1;
                return Ok(&self.s[start + 1..at]);
            }
            at += 1;
        }
        let problem = if quoted {
            tr("a quote opened on line {} isn't closed", "un guillemet ouvert à la ligne {} n'est pas fermé")
        } else {
            tr("a brace opened on line {} isn't closed", "une accolade ouverte à la ligne {} n'est pas fermée")
        };
        Err(fill(problem, &[&self.line(start).to_string()]))
    }

    /// A value: groups, quotes, numbers and macros joined with `#`. A macro that is not defined is kept as
    /// text, and `unknown` hears of it.
    pub fn value(&mut self, unknown: &mut Vec<String>) -> Result<String, String> {
        let mut out = String::new();
        loop {
            self.skip_space();
            if let Some(b'{' | b'"') = self.byte() {
                out.push_str(self.delimited()?);
            } else {
                let word = self.word();
                if word.is_empty() {
                    let problem = tr("a value is missing on line {}", "il manque une valeur à la ligne {}");
                    return Err(fill(problem, &[&self.line(self.at).to_string()]));
                }
                let number = word.bytes().all(|b| b.is_ascii_digit());
                match self.macros.get(&word.to_lowercase()) {
                    Some(text) if !number => {
                        self.macro_text += text.len();
                        if self.macro_text > MOST_MACRO_TEXT {
                            let problem = tr("its macros hold too much text", "ses macros contiennent trop de texte");
                            return Err(problem.to_string());
                        }
                        out.push_str(text);
                    }
                    _ => {
                        if !number {
                            unknown.push(word.to_string());
                        }
                        out.push_str(word);
                    }
                }
            }
            self.skip_space();
            if !self.take(b'#') {
                return Ok(out);
            }
        }
    }
}
