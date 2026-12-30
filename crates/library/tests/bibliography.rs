//! Bibliographies exported as CSL-JSON, BibLaTeX and BibTeX.

mod common;
mod notes;

use common::{MemoryVault, path};
use library::{
    bibliography::{
        BibSource, Bibliography, build_bibliography, matches_filter, parse_filter, render, tex, to_bib, to_csl_json,
    },
    citation::{CslItem, note_to_csl},
    export::{AutoExport, Found, Outcome, export},
    properties::PropertyNames,
    settings::{BibFormat, Settings},
    traits::VaultAccess,
};
use logic::lang::in_english;
use notes::properties;
use serde_json::{Value, json};

fn source(at: &str, json: Value) -> BibSource {
    BibSource { path: path(at), properties: properties(json) }
}

fn notes() -> Vec<BibSource> {
    vec![
        source(
            "References/porterCreatingSharedValue2011.md",
            json!({
                "citekey": "porterCreatingSharedValue2011", "type": "article",
                "title": "Creating Shared Value: How to Reinvent Capitalism",
                "authors": ["[[Michael E. Porter]]", "[[Mark R. Kramer]]"], "published": "2011-01-15", "year": 2011,
                "journal": "Harvard Business Review", "volume": "89", "issue": "1/2", "pages": "62-77",
                "doi": "10.1000/hbr_2011", "status": "processed", "collections": ["[[Strategy]]"],
            }),
        ),
        source(
            "References/garciamarquezCienAnos1967.md",
            json!({
                "citekey": "garciamarquezCienAnos1967", "type": "book", "title": "Cien años de soledad",
                "authors": ["[[Gabriel García Márquez|García Márquez, Gabriel]]"],
                "translators": ["[[Gregory Rabassa]]"], "year": 1967, "publisher": "Editorial Sudamericana",
                "place": "Buenos Aires", "isbn": "9780060883287", "language": "es", "status": "queued",
            }),
        ),
        source(
            "References/whoReport2020.md",
            json!({
                "citekey": "whoReport2020", "type": "report", "title": "R&D 100% {done} #1 $5 a_b ~x^2 \\ok",
                "authors": ["{World Health Organization}"], "year": 2020,
                "url": "https://example.org/r?a=1&b_c=2", "accessed": "2026-11-08",
            }),
        ),
    ]
}

fn built(sources: &[BibSource]) -> Bibliography {
    build_bibliography(sources, &PropertyNames::default(), None)
}

fn ids(items: &[CslItem]) -> Vec<&str> {
    items.iter().map(|i| i.id.as_str()).collect()
}

fn has(out: &str, part: &str) {
    assert!(out.contains(part), "{part}\nis not in\n{out}");
}

#[test]
fn csl_json_is_in_the_order_of_citekeys_whatever_the_order_of_the_notes() {
    let mut reversed = notes();
    reversed.reverse();
    let items = built(&reversed).items;
    assert_eq!(ids(&items), ["garciamarquezCienAnos1967", "porterCreatingSharedValue2011", "whoReport2020"]);
    let json = to_csl_json(&items);
    assert_eq!(json, to_csl_json(&built(&notes()).items));
    has(&json, "\"family\": \"García Márquez\"");
    let back: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(back[0]["translator"], json!([{"family": "Rabassa", "given": "Gregory"}]));
    assert_eq!(back[2]["author"], json!([{"literal": "World Health Organization"}]));
    assert_eq!(back[1]["type"], "article-journal");
}

#[test]
fn biblatex_has_types_names_dates_and_containers_and_escapes_texts() {
    let out = to_bib(&built(&notes()).items, true);
    for part in [
        "@article{porterCreatingSharedValue2011,\n  author = {Porter, Michael E. and Kramer, Mark R.},",
        "journaltitle = {Harvard Business Review}",
        "date = {2011-01-15}",
        "pages = {62--77}",
        "number = {1/2}",
        "doi = {10.1000/hbr_2011}",
        "@book{garciamarquezCienAnos1967,\n  author = {García Márquez, Gabriel},\n  translator = {Rabassa, Gregory},",
        "location = {Buenos Aires}",
        "langid = {es}",
        "@report{whoReport2020,\n  author = {{World Health Organization}},",
        r"title = {{R\&D} 100\% \{done\} \#1 \$5 a\_b \textasciitilde{}x\textasciicircum{}2 \textbackslash{}ok}",
        "url = {https://example.org/r?a=1&b_c=2}",
        "urldate = {2026-11-08}",
    ] {
        has(&out, part);
    }
}

#[test]
fn bibtex_has_a_year_and_a_month_and_none_of_the_fields_of_biblatex() {
    let out = to_bib(&built(&notes()).items, false);
    for part in [
        "journal = {Harvard Business Review}",
        "year = {2011},\n  month = {1}",
        "@techreport{whoReport2020",
        "address = {Buenos Aires}",
    ] {
        has(&out, part);
    }
    for part in ["translator", "urldate", "langid", "date = "] {
        assert!(!out.contains(part), "{part}");
    }
}

/// The value of a field of an entry of a BibTeX file, without escapes and grouping braces.
fn bib_field(out: &str, key: &str, field: &str) -> String {
    let entry = out.split("\n}").find(|entry| entry.contains(&format!("{{{key},"))).unwrap();
    let line = entry.lines().find_map(|line| line.strip_prefix(&format!("  {field} = {{"))).unwrap();
    let mut text = String::new();
    let mut rest = line.strip_suffix("},").unwrap();
    while let Some(c) = rest.chars().next() {
        let written = [(r"\textbackslash{}", '\\'), (r"\textasciitilde{}", '~'), (r"\textasciicircum{}", '^')];
        if let Some((tex, c)) = written.into_iter().find(|(tex, _)| rest.starts_with(tex)) {
            text.push(c);
            rest = &rest[tex.len()..];
        } else if c == '\\' {
            text.extend(rest.chars().nth(1));
            rest = &rest[2..];
        } else {
            text.extend(Some(c).filter(|c| !"{}".contains(*c)));
            rest = &rest[c.len_utf8()..];
        }
    }
    text
}

#[test]
fn every_title_and_author_reads_back_from_biblatex() {
    let out = to_bib(&built(&notes()).items, true);
    assert_eq!(out.matches("\n}").count(), notes().len());
    for note in notes() {
        let item = note_to_csl(&note.properties, &PropertyNames::default()).unwrap();
        assert_eq!(Some(bib_field(&out, &item.id, "title")), item.title);
        assert_eq!(bib_field(&out, &item.id, "author").split(" and ").count(), item.author.unwrap().len());
    }
    assert_eq!(bib_field(&out, "garciamarquezCienAnos1967", "author"), "García Márquez, Gabriel");
}

#[test]
fn csl_json_reads_back_to_the_same_records() {
    let items = built(&notes()).items;
    assert_eq!(serde_json::from_str::<Vec<CslItem>>(&to_csl_json(&items)).unwrap(), items);
    for note in notes() {
        assert!(items.contains(&note_to_csl(&note.properties, &PropertyNames::default()).unwrap()));
    }
}

#[test]
fn missing_and_duplicate_citekeys_bad_keys_and_incomplete_records_are_reported() {
    let mut sources = notes();
    sources.extend([
        source(
            "References/z/dup.md",
            json!({"citekey": "PorterCreatingSharedValue2011", "type": "article", "title": "Copy"}),
        ),
        source("References/nokey.md", json!({"title": "No key"})),
        source(
            "References/bad.md",
            json!({
                "citekey": "has space", "type": "book", "title": "B", "authors": ["A B"], "year": 2000, "publisher": "P",
            }),
        ),
        source("References/thin.md", json!({"citekey": "thin", "type": "book", "title": "Thin"})),
    ]);
    let bib = built(&sources);
    in_english(|| {
        let by = |at: &str| -> Vec<String> {
            bib.problems.iter().filter(|p| p.path == path(at)).map(|p| p.problem.to_string()).collect()
        };
        let used = "citekey also used by References/porterCreatingSharedValue2011.md; left out";
        assert_eq!(by("References/z/dup.md"), [used], "whatever its case, the first path wins");
        assert_eq!(by("References/nokey.md"), ["no citekey; left out"]);
        assert_eq!(by("References/bad.md"), ["citekey has characters BibTeX can't use"]);
        assert_eq!(by("References/thin.md"), ["missing author or editor, issued, publisher"]);
    });
    assert_eq!(bib.items.len(), 5);
}

#[test]
fn a_project_has_its_own_bibliography_by_the_values_of_a_property() {
    let filter = parse_filter("collections: Strategy, Climate").unwrap();
    assert_eq!((filter.property.as_str(), filter.values), ("collections", vec!["Strategy".into(), "Climate".into()]));
    assert_eq!(parse_filter("nonsense"), None);
    let strategy = parse_filter("collections: strategy");
    assert!(matches_filter(&notes()[0].properties, strategy.as_ref()), "[[Strategy]] matches, whatever its case");
    assert!(!matches_filter(&notes()[1].properties, strategy.as_ref()));
    let filter = parse_filter("status: processed, queued");
    let bib = build_bibliography(&notes(), &PropertyNames::default(), filter.as_ref());
    assert_eq!(ids(&bib.items), ["garciamarquezCienAnos1967", "porterCreatingSharedValue2011"]);
    assert_eq!(bib.filtered, 1);
    assert_eq!(render(&[], BibFormat::BibLatex), "");
}

#[test]
fn tex_escapes_every_special_character_once() {
    assert_eq!(tex(r"\{}"), r"\textbackslash{}\{\}");
    assert_eq!(tex("50% & $3 #1 a_b"), r"50\% \& \$3 \#1 a\_b");
}

#[test]
fn entries_follow_the_citekeys_and_not_the_files() {
    let sources = [
        source("References/a.md", json!({"citekey": "zeta", "title": "Z"})),
        source("References/b.md", json!({"citekey": "alpha", "title": "A"})),
    ];
    assert_eq!(ids(&built(&sources).items), ["alpha", "zeta"]);
}

// ---------------------------------------------------------------- the file

fn settings() -> Settings {
    Settings { export_path: "bib/library.json".into(), auto_export: true, ..Settings::default() }
}

#[test]
fn an_export_writes_the_file_and_leaves_it_alone_when_nothing_changed() {
    let vault = MemoryVault::with(&[]);
    let mut settings = settings();
    let first = export(&vault, &settings, &notes(), None).unwrap();
    assert_eq!(first.outcome, Outcome::Written);
    assert_eq!(vault.text("bib/library.json"), Some(to_csl_json(&first.bibliography.items)));
    // As the caller keeps it.
    assert!(first.is_own());
    settings.app.exported = first.path.to_string();
    assert_eq!(export(&vault, &settings, &notes(), None).unwrap().outcome, Outcome::Same);
    assert_eq!(export(&vault, &settings, &notes()[..1], None).unwrap().outcome, Outcome::Written);
}

/// The default name is one that other programs give their own export.
#[test]
fn an_export_leaves_a_file_it_did_not_write_unless_it_is_told_to() {
    let theirs = r#"[{"id": "zotero"}]"#;
    let vault = MemoryVault::with(&[("bib/library.json", theirs)]);
    let mut settings = settings();
    let left = export(&vault, &settings, &notes(), None).unwrap();
    let Outcome::Foreign(found) = &left.outcome else { panic!("{:?}", left.outcome) };
    assert!(!left.is_own());
    assert_eq!(vault.text("bib/library.json").as_deref(), Some(theirs));
    // The yes is for that content, at that path.
    vault.write(&path("bib/library.json"), "[]").unwrap();
    vault.write(&path("bib/other.json"), theirs).unwrap();
    assert!(matches!(export(&vault, &settings, &notes(), Some(found)).unwrap().outcome, Outcome::Foreign(_)));
    let elsewhere = Settings { export_path: "bib/other.json".into(), ..settings.clone() };
    let other = export(&vault, &elsewhere, &notes(), Some(found)).unwrap().outcome;
    assert_eq!(other, Outcome::Foreign(Found { path: path("bib/other.json"), sha256: found.sha256.clone() }));
    assert_eq!(vault.text("bib/other.json").as_deref(), Some(theirs));
    vault.write(&path("bib/library.json"), theirs).unwrap();
    let over = export(&vault, &settings, &notes(), Some(found)).unwrap();
    assert_eq!((&over.outcome, over.is_own()), (&Outcome::Written, true));
    // The library's own from now on, whoever writes in it; not at another path.
    settings.app.exported = over.path.to_string();
    vault.write(&path("bib/library.json"), theirs).unwrap();
    assert_eq!(export(&vault, &settings, &notes(), None).unwrap().outcome, Outcome::Written);
    settings.export_path = "bib/other.json".into();
    assert!(matches!(export(&vault, &settings, &notes(), None).unwrap().outcome, Outcome::Foreign(_)));
}

/// What an earlier version exported: the same content is the library's, unless it is that of no source at all.
#[test]
fn an_export_that_would_not_change_the_file_knows_it_again() {
    let vault = MemoryVault::with(&[]);
    export(&vault, &settings(), &notes(), None).unwrap();
    let same = export(&vault, &settings(), &notes(), None).unwrap();
    assert_eq!((&same.outcome, same.is_own()), (&Outcome::Same, true));
    vault.write(&path("bib/library.json"), &to_csl_json(&[])).unwrap();
    let empty = export(&vault, &settings(), &[], None).unwrap();
    assert_eq!((&empty.outcome, empty.is_own()), (&Outcome::Same, false));
}

/// One build kept a hash of the content where the path is now.
#[test]
fn a_hash_kept_by_an_earlier_build_is_read_and_asks_once() {
    let hash = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let text = format!(r#"{{"exportPath": "bib/library.json", "app": {{"exported": "{hash}"}}}}"#);
    let settings = Settings::from_json(&text).unwrap();
    let vault = MemoryVault::with(&[("bib/library.json", "[1]")]);
    assert!(matches!(export(&vault, &settings, &notes(), None).unwrap().outcome, Outcome::Foreign(_)));
}

#[test]
fn an_export_without_a_file_says_which_setting_to_fix() {
    let vault = MemoryVault::with(&[]);
    let settings = Settings { export_path: " ".into(), ..Settings::default() };
    let error = in_english(|| export(&vault, &settings, &notes(), None).unwrap_err().to_string());
    assert!(error.contains("Set a bibliography file in the Stacks settings first."), "{error}");
}

#[test]
fn an_export_keeps_only_the_notes_the_settings_ask_for() {
    let vault = MemoryVault::with(&[]);
    let settings = Settings { export_filter: "status: queued".into(), ..settings() };
    let result = export(&vault, &settings, &notes(), None).unwrap();
    assert_eq!(ids(&result.bibliography.items), ["garciamarquezCienAnos1967"]);
    assert_eq!(result.bibliography.filtered, 2);
    assert!(vault.exists(&path("bib/library.json")));
}

#[test]
fn each_change_of_a_source_starts_the_wait_again() {
    let mut auto = AutoExport::default();
    let note = path("References/k.md");
    auto.changed(&settings(), &note, 0);
    auto.changed(&settings(), &note, 4000);
    assert!(!auto.due(&settings(), 8000));
    assert!(auto.due(&settings(), 9000));
    assert!(!auto.due(&settings(), 20_000), "once");
}

#[test]
fn only_changes_of_sources_export_and_only_when_asked() {
    let mut auto = AutoExport::default();
    auto.changed(&settings(), &path("Elsewhere/x.md"), 0);
    auto.changed(&settings(), &path("References/k.pdf"), 0);
    assert!(!auto.due(&settings(), 6000));
    let off = Settings { auto_export: false, ..settings() };
    assert!(!Settings::default().auto_export, "off by default");
    auto.changed(&off, &path("References/k.md"), 0);
    assert!(!auto.due(&settings(), 6000));
}

#[test]
fn an_export_that_waits_is_dropped_when_the_setting_is_turned_off_or_the_vault_closes() {
    let mut auto = AutoExport::default();
    let note = path("References/k.md");
    auto.changed(&settings(), &note, 0);
    assert!(!auto.due(&Settings { auto_export: false, ..settings() }, 6000));
    assert!(!auto.due(&settings(), 7000), "it does not come back with the setting");
    auto.changed(&settings(), &note, 7000);
    auto.cancel();
    assert!(!auto.due(&settings(), 20_000));
}
