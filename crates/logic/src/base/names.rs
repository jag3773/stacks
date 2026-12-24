//! What a base says about the library it shows: the note properties it uses, the names it gives them,
//! and the folder it requires. The library's settings are matched to these.

use super::{
    BaseConfig, BaseFilter,
    expr::{Expr, compile},
    lex::{Kind, tokens},
};
use crate::path::VaultPath;

/// The note property a Bases id names: `status` for `status` and `note.status`. `None` for what is
/// not a note's: `file.…`, `formula.…`, `this.…`.
pub fn note_property(id: &str) -> Option<&str> {
    let id = id.trim();
    if ["file.", "formula.", "this."].iter().any(|other| id.starts_with(other)) {
        return None;
    }
    Some(id.strip_prefix("note.").unwrap_or(id)).filter(|name| !name.is_empty())
}

/// The note properties the base refers to, each once: those of `properties`, then of the views, then
/// of the expressions.
pub fn base_property_names(base: &BaseConfig) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |id: &str| {
        if let Some(name) = note_property(id).filter(|name| !out.iter().any(|known| known == name)) {
            out.push(name.to_string());
        }
    };
    base.properties.iter().for_each(|(id, _)| add(id));
    for view in &base.views {
        view.order.iter().for_each(|id| add(id));
        view.group_by.iter().chain(&view.sort).for_each(|s| add(&s.property));
    }
    let mut exprs = Vec::new();
    base.filters.iter().chain(base.views.iter().filter_map(|v| v.filters.as_ref())).for_each(|f| texts(f, &mut exprs));
    exprs.extend(base.formulas.iter().map(|(_, formula)| formula.as_str()));
    exprs.into_iter().flat_map(read_by).for_each(|name| add(&name));
    out
}

/// The names the base shows for note properties: `(property, display name)`.
pub fn base_display_names(base: &BaseConfig) -> Vec<(String, String)> {
    let named = base.properties.iter().filter_map(|(id, conf)| {
        let shown = conf.display_name.as_deref().map(str::trim).filter(|shown| !shown.is_empty())?;
        Some((note_property(id)?.to_string(), shown.to_string()))
    });
    named.collect()
}

/// The one folder the base's own filters require, never the vault's root. Of a folder and another
/// inside it, the inner one; `None` when two folders are apart. A folder that is refused, or only one
/// possibility among others, is not required.
pub fn base_folder(base: &BaseConfig) -> Option<VaultPath> {
    let mut folders = required(&compile(base.filters.as_ref()?));
    folders.retain(|f| !f.is_root());
    let deepest = folders.iter().max_by_key(|f| f.as_str().len())?;
    folders.iter().all(|f| deepest.is_in(f)).then(|| deepest.clone())
}

/// The folders every note that passes must be in.
fn required(expr: &Expr) -> Vec<VaultPath> {
    match expr {
        Expr::InFolder(folder) => vec![folder.clone()],
        Expr::And(list) => list.iter().flat_map(required).collect(),
        Expr::Or(list) => {
            let mut each = list.iter().map(required);
            let mut common = each.next().unwrap_or_default();
            each.for_each(|other| common.retain(|f| other.contains(f)));
            common
        }
        _ => Vec::new(),
    }
}

/// Every expression of a filter, as written.
fn texts<'a>(filter: &'a BaseFilter, out: &mut Vec<&'a str>) {
    match filter {
        BaseFilter::Expr(text) => out.push(text),
        BaseFilter::And(list) | BaseFilter::Or(list) | BaseFilter::Not(list) => {
            list.iter().for_each(|f| texts(f, out));
        }
    }
}

/// The note properties an expression reads: `note.x`, `note["x y"]`, `hasProperty("x")`, and `x`
/// before a comparison. Works on formulas too, whose language is not read otherwise.
fn read_by(expr: &str) -> Vec<String> {
    let kinds = tokens(expr).kinds;
    let mut out = Vec::new();
    for (i, kind) in kinds.iter().enumerate() {
        let Kind::Word(word) = kind else { continue };
        if i > 0 && kinds[i - 1] == Kind::Dot && word != "hasProperty" {
            continue;
        }
        match (word.as_str(), &kinds[i + 1..]) {
            ("note", [Kind::Dot, Kind::Word(name), ..])
            | ("note", [Kind::Open('['), Kind::Str(name), ..])
            | ("hasProperty", [Kind::Open('('), Kind::Str(name), ..]) => out.push(name.clone()),
            ("note" | "file" | "formula" | "this" | "true" | "false", _) => {}
            (name, [Kind::Cmp(_), ..]) => out.push(name.to_string()),
            _ => {}
        }
    }
    out
}
