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

#[derive(Clone, Debug, PartialEq)]
pub struct BibSource {
    pub path: VaultPath,
    pub properties: Vec<(String, PropertyValue)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BibFilter {
    pub property: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BibProblem {
    pub path: VaultPath,
    pub citekey: Option<String>,
    pub problem: Problem,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoCitekey,
    UsedBy(VaultPath),
    BadCitekey,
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
    pub filtered: usize,
}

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

pub fn parse_filter(text: &str) -> Option<BibFilter> {
    let m = re!(r"^\s*([^:]+):(.*)$").captures(text)?;
    let values: Vec<String> = m[2].split(',').map(trim).filter(|v| !v.is_empty()).map(str::to_string).collect();
    (!values.is_empty()).then(|| BibFilter { property: trim(&m[1]).to_string(), values })
}

fn js_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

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
    serde_json::to_string_pretty(items).unwrap_or_default() + "\n"
}
