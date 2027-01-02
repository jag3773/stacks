use saphyr::{Scalar, Yaml, YamlEmitter};

pub const DEFAULT_BASE_NAME: &str = "Stacks";

#[derive(Clone, Copy, Debug)]
pub struct StarterField<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub label: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct StarterBase<'a> {
    pub folder: &'a str,
    pub fields: &'a [StarterField<'a>],
    pub statuses: &'a [String],
    pub formats: &'a [String],
    pub legacy_pdf: &'a str,
}

pub fn free_base_path(exists: impl Fn(&str) -> bool) -> String {
    let numbered = (1..).map(|i| format!("{DEFAULT_BASE_NAME} {i}.base"));
    let mut names = std::iter::once(format!("{DEFAULT_BASE_NAME}.base")).chain(numbered);
    names.find(|path| !exists(path)).unwrap_or_default()
}

pub fn starter_base(new: &StarterBase) -> String {
    let name = |key: &'static str| new.fields.iter().find(|f| f.key == key).map_or(key, |f| f.name);
    let id = |key| text(format!("note.{}", name(key)));
    let note = |key| format!("note[{}]", lit(name(key)));
    let mut sources = vec![new.legacy_pdf, name("attachments")];
    sources.retain(|p| !p.is_empty());
    sources.dedup();

    let shown = |label: &str| map([("displayName", text(label))]);
    let mut properties = vec![(text("formula.name"), shown("Title")), (text("formula.file"), shown("File"))];
    properties.extend(new.fields.iter().map(|f| (text(format!("note.{}", f.name)), shown(f.label))));

    let columns = || vec![text("formula.name"), id("authors"), id("year"), id("added")];
    let with_status = || columns().into_iter().chain([id("status")]).collect();
    let view = |name: &str, filter: String, order| {
        map([("type", text("table")), ("name", text(name)), ("filters", text(filter)), ("order", list(order))])
    };
    let mut views = vec![map([
        ("type", text("table")),
        ("name", text("Library")),
        ("groupBy", map([("property", id("status")), ("direction", text("ASC"))])),
        (
            "order",
            list(
                [text("formula.name"), text("formula.file")]
                    .into_iter()
                    .chain(["authors", "year", "type", "citekey", "collections"].map(id))
                    .collect(),
            ),
        ),
    ])];
    let mut statuses: Vec<&str> = Vec::new();
    for status in new.statuses.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !statuses.contains(&status) {
            statuses.push(status);
            views.push(view(&capitalized(status), format!("{} == {}", note("status"), lit(status)), columns()));
        }
    }
    views.push(view("Unfiled", format!("{}.isEmpty()", note("collections")), with_status()));
    views.push(view("Missing file", missing_file_filter(&sources, new.formats), with_status()));

    let in_folder = text(format!("file.inFolder({})", lit(new.folder)));
    let has_key = text(format!("file.hasProperty({})", lit(name("citekey"))));
    let base = map([
        ("filters", map([("and", list(vec![in_folder, has_key]))])),
        (
            "formulas",
            map([
                ("name", text(format!("file.asLink({})", note("title")))),
                ("file", text(main_file_formula(&sources, new.formats))),
            ]),
        ),
        ("properties", Yaml::Mapping(properties.into_iter().collect())),
        ("views", list(views)),
    ]);
    written(&base)
}

pub(super) fn written(base: &Yaml) -> String {
    let mut out = String::new();
    let _ = YamlEmitter::new(&mut out).dump(base);
    format!("{}\n", out.trim_start_matches("---\n"))
}

pub(super) fn text(s: impl Into<String>) -> Yaml<'static> {
    Yaml::Value(Scalar::String(s.into().into()))
}

pub(super) fn list(items: Vec<Yaml<'static>>) -> Yaml<'static> {
    Yaml::Sequence(items)
}

pub(super) fn map<const N: usize>(entries: [(&str, Yaml<'static>); N]) -> Yaml<'static> {
    Yaml::Mapping(entries.into_iter().map(|(k, v)| (text(k), v)).collect())
}

pub(super) fn lit(s: &str) -> String {
    serde_json::Value::from(s).to_string()
}

fn capitalized(status: &str) -> String {
    let mut chars = status.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

const RESOLVES: &str = "value.asFile()";

fn holds(property: &str, condition: &str) -> String {
    let p = lit(property);
    format!("if(note[{p}].isEmpty(), false, list(note[{p}]).filter({condition}).length > 0)")
}

fn missing_file_filter(sources: &[&str], formats: &[String]) -> String {
    let wanted = if formats.is_empty() {
        RESOLVES.to_string()
    } else {
        let formats: Vec<_> = formats.iter().map(|f| lit(f)).collect();
        format!("{RESOLVES} && [{}].contains({RESOLVES}.ext.lower())", formats.join(", "))
    };
    let held: Vec<_> = sources.iter().map(|p| holds(p, &wanted)).collect();
    format!("!({})", held.join(" || "))
}

pub(super) fn main_file_formula(sources: &[&str], formats: &[String]) -> String {
    let in_format = |f: &String| format!("{RESOLVES} && {RESOLVES}.ext.lower() == {}", lit(f));
    let conditions: Vec<String> = formats.iter().map(in_format).chain([RESOLVES.to_string()]).collect();
    let mut formula = "\"\"".to_string();
    for condition in conditions.iter().rev() {
        for p in sources.iter().rev() {
            let pick = format!("list(note[{}]).filter({condition})[0].asFile().asLink(\"📄\")", lit(p));
            formula = format!("if({}, {pick}, {formula})", holds(p, condition));
        }
    }
    formula
}
