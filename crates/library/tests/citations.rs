//! The citations of a vault: inserted in a draft, and formatted for a folder, a base or a draft.

mod common;
mod notes;

use std::sync::Arc;

use common::{MemoryVault, path};
use library::{
    bibliography::BibSource,
    citations::{
        Citations, Insertion, Kind, Scope, base_scope, cited_by, folder_scope, insertion, picker_refs, records,
        without_bibliography, write_bibliography,
    },
    cite::{CiteChoice, search_refs},
    properties::PropertyNames,
    settings::{CiteFormat, Settings},
    traits::VaultAccess,
};
use logic::{lang::in_english, path::VaultPath};
use notes::properties;
use serde_json::{Value, json};

const NUMERIC: &str = include_str!("fixtures/csl/numeric.csl");

fn source(name: &str, json: Value) -> BibSource {
    BibSource { path: path(&format!("References/{name}.md")), properties: properties(json) }
}

fn library() -> Vec<BibSource> {
    vec![
        source(
            "porterCreatingSharedValue2011",
            json!({
                "citekey": "porterCreatingSharedValue2011", "type": "article", "title": "Creating Shared Value",
                "authors": ["[[Michael E. Porter]]", "[[Mark R. Kramer]]"], "year": 2011,
                "journal": "Harvard Business Review", "volume": "89",
            }),
        ),
        source(
            "hookerLaws1989",
            json!({
                "citekey": "hookerLaws1989", "type": "book", "title": "Of the Laws of Ecclesiastical Polity",
                "authors": ["[[Richard Hooker]]"], "year": 1989, "publisher": "Cambridge University Press",
            }),
        ),
        source(
            "doeUndated",
            json!({
                "citekey": "doeUndated", "type": "book", "title": "Undated Book", "authors": ["Jane Doe"],
                "publisher": "Nowhere Press",
            }),
        ),
    ]
}

fn stems(scope: &Scope) -> Vec<&str> {
    scope.sources.iter().map(|s| s.path.stem()).collect()
}

/// The line after an insertion, and where the cursor is.
fn write(line: &str, at: usize, choice: CiteChoice, format: CiteFormat) -> (String, usize) {
    let Insertion { at, text, cursor, replaced } = insertion(line, at, &[choice], format);
    (format!("{}{text}{}", &line[..at], &line[at + replaced..]), cursor)
}

fn cite(key: &str) -> CiteChoice {
    CiteChoice { key: key.into(), ..CiteChoice::default() }
}

#[test]
fn a_source_found_is_cited_where_the_cursor_is_and_a_second_one_joins_the_citation() {
    let refs = picker_refs(&library(), &PropertyNames::default());
    let found = search_refs(&refs, "porter 2011", 10)[0];
    let (line, cursor) = write("Shared value ", 13, cite(&found.key), CiteFormat::Pandoc);
    assert_eq!(line, "Shared value [@porterCreatingSharedValue2011]");
    assert_eq!(cursor, line.len());
    let (joined, cursor) = write(&line, line.len() - 1, cite("hookerLaws1989"), CiteFormat::Pandoc);
    assert_eq!(joined, "Shared value [@porterCreatingSharedValue2011; @hookerLaws1989]");
    assert_eq!(cursor, joined.len());
}

#[test]
fn a_citation_as_both_formats_joins_the_citation_and_adds_a_link() {
    let (line, _) = write("", 0, cite("hookerLaws1989"), CiteFormat::Both);
    assert_eq!(line, "[@hookerLaws1989] [[hookerLaws1989]]");
    let doe = CiteChoice { locator: Some("4".into()), ..cite("doeUndated") };
    let (line, cursor) = write(&line, 5, doe, CiteFormat::Both);
    assert_eq!(line, "[@hookerLaws1989; @doeUndated, p. 4] [[doeUndated]] [[hookerLaws1989]]");
    assert!(line[..cursor].ends_with("[[doeUndated]]"));
}

#[test]
fn the_bibliography_of_a_draft_has_its_sources_in_order_and_tells_the_unknown_ones() {
    let text = "First [[hookerLaws1989]], then [@porterCreatingSharedValue2011; @missingKey2000; @hookerLaws1989].";
    let resolve = |target: &str| VaultPath::new(&format!("References/{target}.md")).ok();
    let scope = cited_by(&library(), &PropertyNames::default(), &path("Drafts/essay.md"), text, &resolve);
    assert_eq!(stems(&scope), ["hookerLaws1989", "porterCreatingSharedValue2011"]);
    assert_eq!(scope.missing, ["missingKey2000"]);
    assert_eq!(scope.label, "essay");
}

#[test]
fn the_bibliography_of_a_base_or_a_folder_covers_the_sources_in_its_folder() {
    let mut library = library();
    library.push(source("Sub/inner", json!({"citekey": "inner2000", "title": "Inner"})));
    let base = "filters:\n  and:\n    - file.inFolder(\"References/Sub\")\nviews:\n  - type: table\n    name: T\n";
    assert_eq!(stems(&base_scope(&library, base)), ["inner"]);
    assert_eq!(stems(&folder_scope(&library, &path("References/Sub"))), ["inner"]);
    assert_eq!(base_scope(&library, "views:\n  - type: table\n    name: T\n").sources.len(), 4);
    assert_eq!(base_scope(&library, "views: [").sources.len(), 4, "a base that cannot be read has no folder");
}

#[test]
fn a_bibliography_is_formatted_in_a_style_of_the_vault_and_says_what_is_incomplete() {
    let vault = MemoryVault::with(&[("styles/numeric.csl", NUMERIC)]);
    let settings = Settings { citation_style: "styles/numeric.csl".into(), ..Settings::default() };
    let library = library();
    let scope = Scope {
        sources: vec![library[0].clone(), library[2].clone()],
        label: "test".into(),
        missing: vec!["gone2001".into()],
    };
    let citations = Citations::default();
    let copied = citations.format(&vault, &settings, &scope, Kind::Bibliography).unwrap();
    let expected = "[1] M. E. Porter and M. R. Kramer, Creating Shared Value, 2011.\n[2] J. Doe, Undated Book.";
    assert_eq!(copied.formatted.text, expected);
    let message = "copied bibliography of 2 references (Stacks test numeric). Not in your library: gone2001. \
                   Incomplete: doeUndated: issued.";
    assert_eq!(in_english(|| copied.message()), message);

    let settings = Settings { citation_style: "styles/nope.csl".into(), ..settings };
    let error = in_english(|| citations.format(&vault, &settings, &scope, Kind::Citation).unwrap_err().to_string());
    let expected = "couldn't read the citation style styles/nope.csl. Check the path in the Stacks settings.";
    assert_eq!(error, expected);
}

#[test]
fn a_style_is_read_once_and_again_when_its_file_changed() {
    let vault = MemoryVault::with(&[("s.csl", "<style>")]);
    let settings = Settings { citation_style: "s.csl".into(), ..Settings::default() };
    let citations = Citations::default();
    assert!(citations.processor(&vault, &settings).is_err());
    vault.write(&path("s.csl"), NUMERIC).unwrap();
    let first = citations.processor(&vault, &settings).unwrap();
    assert!(Arc::ptr_eq(&first, &citations.processor(&vault, &settings).unwrap()));
    vault.write(&path("s.csl"), &NUMERIC.replace("Stacks test numeric", "Other")).unwrap();
    assert_eq!(citations.processor(&vault, &settings).unwrap().title(), Some("Other"));
}

#[test]
fn a_scope_without_a_citekey_has_nothing_to_format() {
    let scope = Scope {
        sources: vec![source("plain", json!({"title": "No key"}))],
        label: "Drafts".into(),
        missing: Vec::new(),
    };
    let vault = MemoryVault::with(&[]);
    let error = in_english(|| {
        Citations::default().format(&vault, &Settings::default(), &scope, Kind::Citation).unwrap_err().to_string()
    });
    assert_eq!(error, "no references with a citekey in Drafts.");
}

#[test]
fn a_citekey_two_notes_share_is_cited_once() {
    let mut library = library();
    library.push(source("copy", json!({"citekey": "doeUndated", "title": "Copy"})));
    library.push(source("nokey", json!({"title": "No key"})));
    let (items, skipped) = records(&library, &PropertyNames::default());
    assert_eq!(items.len(), 3);
    assert_eq!(skipped, ["nokey"]);
}

#[test]
fn a_bibliography_is_written_in_a_note_and_written_again_in_its_place() {
    let note = "---\ntitle: x\n---\nShared value [@porterCreatingSharedValue2011].\n";
    let once = in_english(|| write_bibliography(note, "Porter. *Creating*."));
    let block = "<!-- stacks:bibliography:start -->\n\nPorter. *Creating*.\n\n<!-- stacks:bibliography:end -->\n";
    assert_eq!(once, format!("{note}\n## Bibliography\n\n{block}"));
    // Written around since: only what is between the markers changes.
    let edited = once.replace("Shared", "A shared") + "After.\n";
    let twice = in_english(|| write_bibliography(&edited, "Hooker."));
    assert_eq!(twice, edited.replace("Porter. *Creating*.", "Hooker."));
    assert_eq!(in_english(|| write_bibliography(&twice, "Hooker.")), twice);
    // What it says is not cited.
    let with_address = write_bibliography(note, "Quist. https://example.org/@quist");
    assert_eq!(without_bibliography(&with_address).matches('@').count(), 1);
    assert_eq!(without_bibliography(note), note);
}
