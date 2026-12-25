use library::{
    bases::{create_library_base, read_library_base},
    properties::PropertyKey::*,
    traits::LibraryError,
};
use logic::base::{BaseFilter, base_folder, parse_base};
use logic::lang::in_english;

use super::*;

#[test]
fn the_library_base_has_a_view_for_each_status_then_unfiled_and_missing_file() {
    let s = setup(&[], |s| {
        s.references_folder = "/Library/Refs/".into();
        for (key, name) in [(Status, "Reading status"), (Collections, "topics"), (Attachments, "files")] {
            s.property_names.set(key, name);
        }
        s.statuses =
            ["queued", "reading", "reviewing", "processed", "shelved", "reading", " "].map(String::from).to_vec();
        s.preferred_formats = ["epub", "pdf"].map(String::from).to_vec();
        s.legacy_pdf_property = "scan".into();
    });
    let made = create_library_base(&s.library).unwrap();
    assert_eq!(made.as_str(), "Stacks.base");
    let base = parse_base(&s.text("Stacks.base")).unwrap();
    assert_eq!(base_folder(&base), Some(path("Library/Refs")));
    let views: Vec<_> = base.views.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(views, ["Library", "Queued", "Reading", "Reviewing", "Processed", "Shelved", "Unfiled", "Missing file"]);
    let filter = |i: usize| match &base.views[i].filters {
        Some(BaseFilter::Expr(e)) => e.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(filter(2), r#"note["Reading status"] == "reading""#);
    assert_eq!(filter(6), r#"note["topics"].isEmpty()"#);
    // The older PDF property is read before the attachments, as Stacks does.
    let missing = filter(7);
    assert!(missing.find("scan") < missing.find("files") && missing.contains(r#"["epub", "pdf"]"#), "{missing}");
    assert_eq!(base.views[0].order[1], "formula.file");
}

#[test]
fn a_status_with_quotes_stays_one_text() {
    let s = setup(&[], |s| s.statuses = vec!["to \"check\"".into()]);
    create_library_base(&s.library).unwrap();
    let base = parse_base(&s.text("Stacks.base")).unwrap();
    assert_eq!(base.views[1].filters, Some(BaseFilter::Expr(r#"note["status"] == "to \"check\"""#.into())));
}

#[test]
fn a_new_base_takes_a_free_name_and_is_read_back_as_the_settings_it_was_made_from() {
    let mine = "views: []\n";
    let s = setup(&[("Stacks.base", mine), ("References/a.md", "---\nmood: x\n---\n")], |s| {
        s.property_names.set(Title, "name: full");
        s.property_names.set(Citekey, "Citation Key");
    });
    let made = create_library_base(&s.library).unwrap();
    assert_eq!((made.as_str(), s.text("Stacks.base").as_str()), ("Stacks 1.base", mine));
    let fields = read_library_base(&s.library, &made).unwrap();
    assert_eq!(fields.folder, Some(path("References")));
    assert!(fields.properties.contains(&"mood".to_string()), "those of the notes are offered too");
    let mut again = library::settings::Settings::default();
    again.adopt_base(made.as_str(), Some(&fields), false);
    assert_eq!(again.property_names, s.library.settings().property_names);
}

#[test]
fn a_base_that_cannot_be_made_or_read_says_why() {
    let s = with(&[("Broken.base", "views: 3\n")]);
    let why = read_library_base(&s.library, &path("Broken.base")).unwrap_err().to_string();
    assert!(why.contains("Broken.base") && why.contains("views"), "{why}");
    assert!(matches!(read_library_base(&s.library, &path("None.base")), Err(LibraryError::NotFound(_))));
    s.vault.disk.fail(Op::Create, "", LibraryError::Io("disk".into()));
    assert_eq!(create_library_base(&s.library), Err(LibraryError::Io("disk".into())));
    s.library.cancel();
    assert_eq!(create_library_base(&s.library), Err(LibraryError::Cancelled));
}

#[test]
fn a_file_that_is_yaml_but_no_base_says_what_is_wrong() {
    for (text, reason) in [
        ("views: {}\n", "views must be a list"),
        ("not a Base\n", "isn't a Base"),
        ("filters:\n  maybe: []\n", "exactly one of"),
    ] {
        let s = with(&[("X.base", text)]);
        let why = in_english(|| read_library_base(&s.library, &path("X.base"))).unwrap_err().to_string();
        assert!(why.contains(reason), "{text:?}: {why}");
    }
}
