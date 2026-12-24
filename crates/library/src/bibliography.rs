//! A bibliography made from notes, as CSL-JSON, BibLaTeX or BibTeX. The same notes always give the same
//! text (entries in the order of their citekeys, fields in one order), so that a file kept in git changes
//! only where the library did.

mod bibtex;

use std::{collections::HashMap, fmt};

use logic::{front::PropertyValue, lang::tr, path::VaultPath};

pub use bibtex::{tex, to_bib};

use crate::{
    citation::{CslItem, field_labels, missing_fields, note_to_csl, plain_text, property},
    js::{re, trim},
    properties::PropertyNames,
    settings::BibFormat,
    text::as_text,
};

/// A note to cite or export, with its properties.
#[derive(Clone, Debug, PartialEq)]
pub struct BibSource {
    pub path: VaultPath,
    pub properties: Vec<(String, PropertyValue)>,
}

/// Keeps the notes whose property holds one of the values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BibFilter {
    pub property: String,
    pub values: Vec<String>,
}

/// What is wrong with a note of a bibliography.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BibProblem {
    pub path: VaultPath,
    pub citekey: Option<String>,
    pub problem: Problem,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoCitekey,
    /// Another note, read first, has the same citekey.
    UsedBy(VaultPath),
    /// The citekey has characters that break a BibTeX file.
    BadCitekey,
    /// Fields its type needs, as `missing_fields` names them.
    Missing(Vec<&'static str>),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NoCitekey => f.write_str(tr("no citekey; left out", "sans clé de citation ; laissée de côté")),
            Problem::UsedBy(first) => {
                let (used, out) = (
                    tr("citekey also used by", "clé de citation déjà prise par"),
                    tr("; left out", " ; laissée de côté"),
                );
                write!(f, "{used} {first}{out}")
            }
            Problem::BadCitekey => f.write_str(tr(
                "citekey has characters BibTeX can't use",
                "la clé de citation a des caractères que BibTeX refuse",
            )),
            Problem::Missing(fields) => write!(f, "{} {}", tr("missing", "il manque :"), field_labels(fields)),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bibliography {
    pub items: Vec<CslItem>,
    pub problems: Vec<BibProblem>,
    /// How many notes the filter left out.
    pub filtered: usize,
}

/// The note's property holds one of the filter's values, whatever their case; links count as their target.
/// Without a filter, every note passes.
pub fn matches_filter(properties: &[(String, PropertyValue)], filter: Option<&BibFilter>) -> bool {
    let value = |s: &str| plain_text(s).to_lowercase();
    let Some(filter) = filter.filter(|f| !trim(&f.property).is_empty()) else { return true };
    let wanted: Vec<String> = filter.values.iter().map(|v| value(v)).filter(|v| !v.is_empty()).collect();
    let has = |s: &str| wanted.contains(&value(s));
    wanted.is_empty()
        || match property(properties, trim(&filter.property)) {
            Some(PropertyValue::List(items)) => items.iter().any(|item| has(item)),
            Some(one) => has(&as_text(one)),
            None => false,
        }
}

/// Reads "status: queued, reading". `None` for a text that is not a filter.
pub fn parse_filter(text: &str) -> Option<BibFilter> {
    let m = re!(r"^\s*([^:]+):(.*)$").captures(text)?;
    let values: Vec<String> = m[2].split(',').map(trim).filter(|v| !v.is_empty()).map(str::to_string).collect();
    (!values.is_empty()).then(|| BibFilter { property: trim(&m[1]).to_string(), values })
}

/// The order of JavaScript's `<`, so that the plugin and the app write the same file.
fn js_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The records of the notes, in the order of their citekeys, and what is wrong with them. Of two notes
/// with one citekey, whatever its case, the first by path is kept.
pub fn build_bibliography(sources: &[BibSource], names: &PropertyNames, filter: Option<&BibFilter>) -> Bibliography {
    let mut out = Bibliography::default();
    let mut seen: HashMap<String, &VaultPath> = HashMap::new();
    let mut sources: Vec<&BibSource> = sources.iter().collect();
    sources.sort_by(|a, b| js_order(a.path.as_str(), b.path.as_str()));
    for source in sources {
        if !matches_filter(&source.properties, filter) {
            out.filtered += 1;
            continue;
        }
        let item = note_to_csl(&source.properties, names);
        let citekey = item.as_ref().map(|item| item.id.clone());
        let mut report =
            |problem| out.problems.push(BibProblem { path: source.path.clone(), citekey: citekey.clone(), problem });
        let Some(item) = item else {
            report(Problem::NoCitekey);
            continue;
        };
        if let Some(first) = seen.get(&item.id.to_lowercase()) {
            report(Problem::UsedBy((*first).clone()));
            continue;
        }
        seen.insert(item.id.to_lowercase(), &source.path);
        if !re!(r##"^[^\s,{}()"#%'=~\\]+$"##).is_match(&item.id) {
            report(Problem::BadCitekey);
        }
        let missing = missing_fields(&item);
        if !missing.is_empty() {
            report(Problem::Missing(missing));
        }
        out.items.push(item);
    }
    out.items.sort_by(|a, b| js_order(&a.id, &b.id));
    out
}

pub fn render(items: &[CslItem], format: BibFormat) -> String {
    match format {
        BibFormat::CslJson => to_csl_json(items),
        BibFormat::BibLatex | BibFormat::BibTex => to_bib(items, format == BibFormat::BibLatex),
    }
}

pub fn to_csl_json(items: &[CslItem]) -> String {
    // The records are plain texts and numbers: nothing in them can fail to be written.
    serde_json::to_string_pretty(items).unwrap_or_default() + "\n"
}
