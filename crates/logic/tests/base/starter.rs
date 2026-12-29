//! The base Stacks writes for a new library reads back as what it was made from.

use logic::base::{
    BaseFilter, StarterBase, StarterField, base_display_names, base_folder, base_property_names, free_base_path,
    parse_base, starter_base,
};

const KEYS: [&str; 9] =
    ["citekey", "type", "title", "authors", "year", "collections", "status", "attachments", "added"];

fn fields<'a>(renamed: &[(&str, &'a str)]) -> Vec<StarterField<'a>> {
    let name = |key: &'static str| renamed.iter().find(|(k, _)| *k == key).map_or(key, |(_, n)| *n);
    KEYS.iter().map(|&key| StarterField { key, name: name(key), label: key }).collect()
}

fn starter(folder: &str, fields: &[StarterField]) -> String {
    let statuses = ["queued", " reading ", "", "queued"].map(String::from);
    let formats = ["pdf", "epub"].map(String::from);
    starter_base(&StarterBase { folder, fields, statuses: &statuses, formats: &formats, legacy_pdf: "pdf" })
}

#[test]
fn the_starter_base_survives_awkward_names() {
    let fields = fields(&[("title", "name: full"), ("status", "Reader's Status"), ("citekey", "Citation Key")]);
    for folder in ["My Library/Refs", "Research: Papers", "Reader's Library", "\"Quoted\" #1", "yes", "# é 📄"] {
        let base = parse_base(&starter(folder, &fields)).unwrap();
        assert_eq!(base_folder(&base).unwrap().as_str(), folder);
        assert_eq!(base.formulas[0].1, r#"file.asLink(note["name: full"])"#);
        assert_eq!(base.views[1].filters, Some(BaseFilter::Expr(r#"note["Reader's Status"] == "queued""#.into())));
        let names = base_display_names(&base);
        let expected: Vec<_> = fields.iter().map(|f| (f.name.to_string(), f.label.to_string())).collect();
        assert_eq!(names, expected, "every field is read back");
        assert_eq!(base_property_names(&base)[..KEYS.len()], fields.iter().map(|f| f.name).collect::<Vec<_>>());
    }
}

#[test]
fn the_starter_base_has_a_view_for_each_status() {
    let base = parse_base(&starter("References", &fields(&[]))).unwrap();
    let views: Vec<_> = base.views.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(views, ["Library", "Queued", "Reading", "Unfiled", "Missing file"]);
    assert_eq!(base.views[0].group_by.as_ref().unwrap().property, "note.status");
    assert_eq!(base.views[1].order, ["formula.name", "note.authors", "note.year", "note.added"]);
    assert_eq!(base.views[3].filters, Some(BaseFilter::Expr(r#"note["collections"].isEmpty()"#.into())));
}

#[test]
fn the_file_formulas_are_those_of_the_plugin() {
    let base = parse_base(&starter("References", &fields(&[]))).unwrap();
    let holds = |p: &str, cond: &str| {
        format!(r#"if(note["{p}"].isEmpty(), false, list(note["{p}"]).filter({cond}).length > 0)"#)
    };
    let wanted = r#"value.asFile() && ["pdf", "epub"].contains(value.asFile().ext.lower())"#;
    let missing = format!("!({} || {})", holds("pdf", wanted), holds("attachments", wanted));
    assert_eq!(base.views[4].filters, Some(BaseFilter::Expr(missing)));
    let pdf = r#"value.asFile() && value.asFile().ext.lower() == "pdf""#;
    let first = format!(r#"if({}, list(note["pdf"]).filter({pdf})[0].asFile().asLink("📄"), if("#, holds("pdf", pdf));
    assert!(base.formulas[1].1.starts_with(&first), "{}", base.formulas[1].1);
    assert!(base.formulas[1].1.ends_with(r#".asLink("📄"), ""))))))"#));
}

#[test]
fn a_new_base_never_takes_a_name_in_use() {
    assert_eq!(free_base_path(|_| false), "Stacks.base");
    assert_eq!(free_base_path(|p| ["Stacks.base", "Stacks 1.base"].contains(&p)), "Stacks 2.base");
    assert_eq!(free_base_path(|p| p == "Library.base"), "Stacks.base");
}
