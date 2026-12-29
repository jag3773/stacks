//! A `.bib` file as entries, with its macros in place. As in BibTeX, all that is outside an entry is a
//! comment. An entry that is not well formed is named and skipped; reading goes on at the next line that
//! starts one.

use std::collections::HashSet;

use logic::lang::tr;

use super::reader::Reader;
use crate::importers::record::{Diagnostic, fill};

/// An entry as written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// In lower case, without its `@`.
    pub kind: String,
    /// Empty when the entry has none.
    pub key: String,
    /// Names in lower case and values without their delimiters, in the order of the file.
    pub fields: Vec<(String, String)>,
    pub line: usize,
}

impl Entry {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
    }
}

/// The entries of a file, and what is wrong with the others.
pub fn parse_entries(text: &str) -> (Vec<Entry>, Vec<Diagnostic>) {
    let mut reader = Reader::new(text);
    reader.read();
    (reader.entries, reader.diagnostics)
}

impl Reader<'_> {
    /// The type of the entry after an `@`, and what closes it; `None` when the `@` is in a comment.
    fn head(&mut self) -> Option<(String, u8)> {
        let start = self.at;
        self.skip_space();
        let rest = self.rest();
        let kind = &rest[..rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len())];
        self.at += kind.len();
        self.skip_space();
        let close = match self.byte() {
            Some(b'{') if !kind.is_empty() => b'}',
            Some(b'(') if !kind.is_empty() => b')',
            _ => {
                self.at = start;
                return None;
            }
        };
        Some((kind.to_lowercase(), close))
    }

    fn read(&mut self) {
        while let Some(found) = self.rest().find('@') {
            let start = self.at + found;
            self.at = start + 1;
            let Some((kind, close)) = self.head() else { continue };
            let line = self.line(start);
            let done = match kind.as_str() {
                "comment" | "preamble" => self.skip_group(close),
                "string" => self.define(close, line),
                _ => self.entry(&kind, close, line),
            };
            let Err(why) = done else { continue };
            let label = tr("@{} on line {}", "@{}, ligne {}");
            let skipped = tr("{}; skipped", "{} ; ignorée");
            self.diagnostics.push(Diagnostic::new(fill(label, &[&kind, &line.to_string()]), fill(skipped, &[&why])));
            let bytes = self.s.as_bytes();
            let next = (start + 1..bytes.len()).find(|i| matches!(bytes[*i], b'\n' | b'\r') && self.entry_after(*i));
            self.at = next.map_or(self.s.len(), |end| end + 1);
        }
    }

    fn skip_group(&mut self, close: u8) -> Result<(), String> {
        if close == b'}' {
            return self.delimited().map(drop);
        }
        let rest = self.rest();
        self.at += rest.find(')').map_or(rest.len(), |end| end + 1);
        Ok(())
    }

    /// `@string{name = value}`.
    fn define(&mut self, close: u8, line: usize) -> Result<(), String> {
        self.at += 1;
        self.skip_space();
        let name = self.name().ok_or(tr("a @string without a name", "une @string sans nom"))?;
        let mut unknown = Vec::new();
        let value = self.value(&mut unknown);
        let problem = tr("@string uses an undefined macro \"{}\"", "@string utilise une macro non définie, « {} »");
        let label = fill(tr("line {}", "ligne {}"), &[&line.to_string()]);
        self.diagnostics.extend(unknown.iter().map(|name| Diagnostic::new(&label, fill(problem, &[name]))));
        self.macros.insert(name, value?);
        self.skip_space();
        self.take(close);
        Ok(())
    }

    fn entry(&mut self, kind: &str, close: u8, line: usize) -> Result<(), String> {
        let unclosed = || tr("the entry isn't closed", "l'entrée n'est pas fermée").to_string();
        self.at += 1;
        self.skip_space();
        let start = self.at;
        let mut key = self.word();
        self.skip_space();
        match self.byte() {
            // `@article{title = …`: there is no key.
            Some(b'=') => (self.at, key) = (start, ""),
            Some(b',') => self.at += 1,
            Some(b) if b == close => {}
            _ => {
                let problem =
                    tr("the key \"{}\" isn't followed by a comma", "la clé « {} » n'est pas suivie d'une virgule");
                return Err(fill(problem, &[key]));
            }
        }
        let label =
            if key.is_empty() { fill(tr("line {}", "ligne {}"), &[&line.to_string()]) } else { key.to_string() };
        let mut entry = Entry { kind: kind.to_string(), key: key.to_string(), fields: Vec::new(), line };
        let mut names = HashSet::new();
        loop {
            self.skip_space();
            if self.take(close) {
                break;
            }
            if self.take(b',') {
                continue;
            }
            if self.byte().is_none() {
                return Err(unclosed());
            }
            let Some(name) = self.name() else {
                if self.byte() == Some(b'@') {
                    return Err(unclosed());
                }
                let problem = tr("can't read a field on line {}", "champ illisible à la ligne {}");
                return Err(fill(problem, &[&self.line(self.at).to_string()]));
            };
            let mut unknown = Vec::new();
            let value = self.value(&mut unknown);
            for word in unknown {
                let problem = tr(
                    "undefined macro \"{}\" in {}, kept as text",
                    "macro non définie « {} » dans {}, gardée comme texte",
                );
                self.diagnostics.push(Diagnostic::new(&label, fill(problem, &[&word, &name])));
            }
            let value = value?;
            if names.insert(name.clone()) {
                entry.fields.push((name, value));
            } else {
                let problem =
                    tr("{} appears twice; the first is kept", "{} apparaît deux fois ; la première est gardée");
                self.diagnostics.push(Diagnostic::new(&label, fill(problem, &[&name])));
            }
        }
        self.entries.push(entry);
        Ok(())
    }
}
