use logic::lang::tr;

use crate::{
    importers::record::{Diagnostic, fill},
    js::{re, trim},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RisRecord {
    pub tags: Vec<(String, Vec<String>)>,
    pub line: usize,
}

impl RisRecord {
    fn push(&mut self, tag: &str, value: &str) {
        match self.tags.iter_mut().find(|(t, _)| t == tag) {
            Some((_, values)) => values.push(value.to_string()),
            None => self.tags.push((tag.to_string(), vec![value.to_string()])),
        }
    }

    fn extend(&mut self, tag: &str, line: &str) {
        let value = self.tags.iter_mut().find(|(t, _)| t == tag).and_then(|(_, values)| values.last_mut());
        if let Some(value) = value {
            value.push(if matches!(tag, "AB" | "N1" | "N2") { '\n' } else { ' ' });
            value.push_str(line);
        }
    }

    pub fn all(&self, tags: &[&str]) -> Vec<&str> {
        let values = |tag: &&str| self.tags.iter().find(|(t, _)| t == tag).map(|(_, values)| values);
        let values = tags.iter().filter_map(values).flatten();
        values.map(|v| trim(v)).filter(|v| !v.is_empty()).collect()
    }

    pub fn one(&self, tags: &[&str]) -> Option<String> {
        self.all(tags).first().map(|v| v.to_string())
    }
}

pub fn parse_ris_records(text: &str) -> (Vec<RisRecord>, Vec<Diagnostic>) {
    let mut records = Vec::new();
    let mut diagnostics = Vec::new();
    let mut open: Option<(RisRecord, String)> = None;
    let mut stray = 0;
    let mut unended = |record: &RisRecord, problem: &str| {
        let label = fill(tr("line {}", "ligne {}"), &[&record.line.to_string()]);
        diagnostics.push(Diagnostic::new(label, problem));
    };
    let lines = text.split('\n').flat_map(|line| line.strip_suffix('\r').unwrap_or(line).split('\r'));
    for (i, line) in lines.enumerate() {
        let line = line.trim_end_matches(crate::js::is_space);
        if line.is_empty() {
            continue;
        }
        let Some(m) = re!(r"^([A-Z][A-Z0-9])\s{1,2}-(?: (.*)|\s*)$").captures(line) else {
            match &mut open {
                Some((record, tag)) => record.extend(tag, trim(line)),
                None => stray += 1,
            }
            continue;
        };
        let value = m.get(2).map_or("", |value| trim(value.as_str()));
        match (&m[1], &mut open) {
            ("TY", _) => {
                if let Some((record, _)) = open.take() {
                    unended(
                        &record,
                        tr(
                            "the record has no ER line; it ends where the next one starts",
                            "la référence n'a pas de ligne ER ; elle s'arrête où commence la suivante",
                        ),
                    );
                    records.push(record);
                }
                let mut record = RisRecord { tags: Vec::new(), line: i + 1 };
                record.push("TY", value);
                open = Some((record, "TY".to_string()));
            }
            (_, None) => stray += 1,
            ("ER", _) => records.extend(open.take().map(|(record, _)| record)),
            (tag, Some((record, last))) => {
                record.push(tag, value);
                *last = tag.to_string();
            }
        }
    }
    if let Some((record, _)) = open {
        let problem = tr(
            "the record has no ER line at the end of the file",
            "la référence n'a pas de ligne ER à la fin du fichier",
        );
        unended(&record, problem);
        records.push(record);
    }
    if stray > 0 {
        let problem = if stray == 1 {
            tr("{} line outside any record ignored", "{} ligne hors de toute référence ignorée")
        } else {
            tr("{} lines outside any record ignored", "{} lignes hors de toute référence ignorées")
        };
        diagnostics.push(Diagnostic::new(tr("file", "fichier"), fill(problem, &[&stray.to_string()])));
    }
    (records, diagnostics)
}
