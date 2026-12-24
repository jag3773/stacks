//! Reading a `.base` file. Its shape is checked as it is read, with the words of the plugin.

use std::fmt;

use saphyr::{LoadableYamlNode, Scalar, Yaml};
use saphyr_parser::{Event, Parser};

use super::{BaseConfig, BaseFilter, BaseProperty, BaseSort, BaseView};
use crate::lang::tr;

/// Why a file is not a base we can use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseError {
    /// It is not YAML; the text is the YAML reader's.
    Yaml(String),
    /// It is YAML, but not a base.
    NotABase,
    /// One part has the wrong shape: where it is (`views[0].order`), and what it must be.
    Shape { at: String, must: Must },
}

/// What a part of a base must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Must {
    BeMapping,
    BeList,
    BeListOfNames,
    BeListOfMappings,
    BeFilter,
    HaveOneOperator,
}

impl fmt::Display for Must {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Must::BeMapping => tr("must be a mapping", "doit être un ensemble de clés"),
            Must::BeList => tr("must be a list", "doit être une liste"),
            Must::BeListOfNames => tr("must be a list of property names", "doit être une liste de noms de propriétés"),
            Must::BeListOfMappings => tr("must be a list of mappings", "doit être une liste d'ensembles de clés"),
            Must::BeFilter => {
                tr("must be an expression or an and/or/not list", "doit être une expression ou une liste and/or/not")
            }
            Must::HaveOneOperator => {
                tr("must have exactly one of and, or, not", "doit avoir une seule des clés and, or, not")
            }
        })
    }
}

impl fmt::Display for BaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BaseError::Yaml(why) => f.write_str(why),
            BaseError::NotABase => f.write_str(tr(
                "it isn't a Base (expected filters, properties or views)",
                "ce n'est pas une Base (filters, properties ou views attendus)",
            )),
            BaseError::Shape { at, must } => write!(f, "{at} {must}"),
        }
    }
}

impl std::error::Error for BaseError {}

fn wrong<T>(at: impl Into<String>, must: Must) -> Result<T, BaseError> {
    Err(BaseError::Shape { at: at.into(), must })
}

/// How deep a base may nest. No real one comes near, and what reads the YAML into a tree has no limit
/// of its own: deep enough, a file would end the program by exhausting the stack.
const DEEPEST: usize = 100;

fn too_deep(yaml: &str) -> bool {
    let mut depth = 0usize;
    // An error ends the walk: the reading that follows reports it.
    Parser::new_from_str(yaml).map_while(Result::ok).any(|(event, _)| {
        match event {
            Event::SequenceStart(..) | Event::MappingStart(..) => depth += 1,
            Event::SequenceEnd | Event::MappingEnd => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > DEEPEST
    })
}

/// The base written in `yaml`.
pub fn parse_base(yaml: &str) -> Result<BaseConfig, BaseError> {
    let yaml = yaml.trim_start_matches('\u{feff}');
    if too_deep(yaml) {
        return Err(BaseError::Yaml(tr("it is nested too deeply", "l'imbrication est trop profonde").to_string()));
    }
    let documents = Yaml::load_from_str(yaml).map_err(|e| BaseError::Yaml(e.to_string()))?;
    let Some(top @ Yaml::Mapping(_)) = documents.first() else { return Err(BaseError::NotABase) };
    let filters = field(top, "filters").map(|f| filter(f, "filters")).transpose()?;
    let properties = entries(top, "properties")?
        .map(|(id, conf)| (id, BaseProperty { display_name: field(conf, "displayName").and_then(text) }))
        .collect();
    let formulas = entries(top, "formulas")?.map(|(name, formula)| (name, plain(formula))).collect();
    let views = match field(top, "views") {
        None => Vec::new(),
        Some(Yaml::Sequence(views)) => {
            views.iter().enumerate().map(|(i, v)| view(v, &format!("views[{i}]"))).collect::<Result<_, _>>()?
        }
        Some(_) => return wrong("views", Must::BeList),
    };
    Ok(BaseConfig { filters, properties, formulas, views })
}

fn view(node: &Yaml, at: &str) -> Result<BaseView, BaseError> {
    if !matches!(node, Yaml::Mapping(_)) {
        return wrong(at, Must::BeMapping);
    }
    let order = match field(node, "order") {
        None => Vec::new(),
        Some(Yaml::Sequence(names)) if names.iter().all(|n| text(n).is_some()) => {
            names.iter().filter_map(text).collect()
        }
        Some(_) => return wrong(format!("{at}.order"), Must::BeListOfNames),
    };
    let group_by = match field(node, "groupBy") {
        None => None,
        Some(group @ Yaml::Mapping(_)) => sort(group),
        Some(_) => return wrong(format!("{at}.groupBy"), Must::BeMapping),
    };
    let sorts = match field(node, "sort") {
        None => Vec::new(),
        Some(Yaml::Sequence(sorts)) if sorts.iter().all(|s| matches!(s, Yaml::Mapping(_))) => {
            sorts.iter().filter_map(sort).collect()
        }
        Some(_) => return wrong(format!("{at}.sort"), Must::BeListOfMappings),
    };
    Ok(BaseView {
        kind: field(node, "type").map(plain).unwrap_or_default(),
        name: field(node, "name").map(plain).unwrap_or_default(),
        filters: field(node, "filters").map(|f| filter(f, &format!("{at}.filters"))).transpose()?,
        order,
        sort: sorts,
        group_by,
        limit: match field(node, "limit") {
            Some(Yaml::Value(Scalar::Integer(n))) => usize::try_from(*n).ok(),
            _ => None,
        },
    })
}

fn filter(node: &Yaml, at: &str) -> Result<BaseFilter, BaseError> {
    if let Some(expr) = text(node) {
        return Ok(BaseFilter::Expr(expr));
    }
    let Yaml::Mapping(map) = node else { return wrong(at, Must::BeFilter) };
    let only = map.iter().next().filter(|_| map.len() == 1).and_then(|(k, v)| Some((text(k)?, v)));
    let Some((key, list)) = only.filter(|(k, _)| matches!(k.as_str(), "and" | "or" | "not")) else {
        return wrong(at, Must::HaveOneOperator);
    };
    let Yaml::Sequence(list) = list else { return wrong(format!("{at}.{key}"), Must::BeList) };
    let list =
        list.iter().enumerate().map(|(i, f)| filter(f, &format!("{at}.{key}[{i}]"))).collect::<Result<_, _>>()?;
    Ok(match key.as_str() {
        "and" => BaseFilter::And(list),
        "or" => BaseFilter::Or(list),
        _ => BaseFilter::Not(list),
    })
}

/// A sort without a property sorts nothing.
fn sort(node: &Yaml) -> Option<BaseSort> {
    let descending = field(node, "direction").is_some_and(|d| plain(d).eq_ignore_ascii_case("desc"));
    Some(BaseSort { property: field(node, "property").and_then(text)?, descending })
}

/// The keys and values under `key`; none when it is absent.
fn entries<'a>(top: &'a Yaml, key: &str) -> Result<impl Iterator<Item = (String, &'a Yaml<'a>)>, BaseError> {
    let map = match field(top, key) {
        None => None,
        Some(Yaml::Mapping(map)) => Some(map),
        Some(_) => return wrong(key, Must::BeMapping),
    };
    Ok(map.into_iter().flatten().map(|(k, v)| (plain(k), v)))
}

fn field<'a>(node: &'a Yaml, key: &str) -> Option<&'a Yaml<'a>> {
    let Yaml::Mapping(map) = node else { return None };
    map.iter().find(|(k, _)| matches!(k, Yaml::Value(Scalar::String(s)) if s == key)).map(|(_, v)| v)
}

fn text(node: &Yaml) -> Option<String> {
    match node {
        Yaml::Value(Scalar::String(s)) => Some(s.to_string()),
        _ => None,
    }
}

/// A single value as text: a view may be named `2026`.
fn plain(node: &Yaml) -> String {
    match node {
        Yaml::Value(Scalar::String(s)) => s.to_string(),
        Yaml::Value(Scalar::Integer(n)) => n.to_string(),
        Yaml::Value(Scalar::FloatingPoint(n)) => n.to_string(),
        Yaml::Value(Scalar::Boolean(b)) => b.to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::in_english;

    #[test]
    fn what_is_not_a_base_says_why() {
        for (yaml, why) in [
            ("not a Base", "it isn't a Base (expected filters, properties or views)"),
            ("", "it isn't a Base (expected filters, properties or views)"),
            ("[1, 2]", "it isn't a Base (expected filters, properties or views)"),
            ("views: {}", "views must be a list"),
            ("views: [3]", "views[0] must be a mapping"),
            ("views: [{order: nope}]", "views[0].order must be a list of property names"),
            ("views: [{order: [a, 3]}]", "views[0].order must be a list of property names"),
            ("views: [{}, {groupBy: x}]", "views[1].groupBy must be a mapping"),
            ("views: [{sort: [1]}]", "views[0].sort must be a list of mappings"),
            ("views: [{filters: 3}]", "views[0].filters must be an expression or an and/or/not list"),
            ("filters: 42", "filters must be an expression or an and/or/not list"),
            ("filters: {and: x}", "filters.and must be a list"),
            ("filters: {and: [a, {not: [[]]}]}", "filters.and[1].not[0] must be an expression or an and/or/not list"),
            ("filters: {maybe: []}", "filters must have exactly one of and, or, not"),
            ("filters: {and: [], or: []}", "filters must have exactly one of and, or, not"),
            ("properties: []", "properties must be a mapping"),
            ("formulas: x", "formulas must be a mapping"),
        ] {
            let error = parse_base(yaml).unwrap_err();
            assert_eq!(in_english(|| error.to_string()), why, "{yaml}");
        }
        assert_eq!(parse_base("views: {}").unwrap_err().to_string(), "views doit être une liste");
        assert_eq!(parse_base("{}"), Ok(BaseConfig::default()));
    }
}
