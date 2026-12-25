//! The rows of a base over a vault on disk.

use logic::{
    base::{BaseSort, StarterBase, parse_base, starter_base},
    front::PropertyValue,
};
use platform::scratch::TempDir;
use query::{Line, RowSet, Unsupported, View};
use store::{Index, Vault, VaultPath};

struct Library {
    _dirs: [TempDir; 2],
    vault: Vault,
    index: Index,
}

fn library(name: &str) -> Library {
    let dirs = [TempDir::new(name), TempDir::new(&format!("{name}-cache"))];
    let vault = Vault::open(&dirs[0]).unwrap();
    for (path, text) in [
        ("Refs/Walden.md", "---\ntitle: Walden\nyear: 1854\nstatus: read\nauthors: [Thoreau]\nowned: true\n---\n"),
        (
            "Refs/Mind.md",
            "---\ntitle: The Extended Mind\nyear: 1998\nstatus: reading\nauthors: [\"[[Clark]]\", Chalmers]\n---\n#mind/body\n",
        ),
        ("Refs/Été.md", "---\ntitle:\nyear: 1945\nstatus: Reading\n---\n"),
        ("Refs/old/Shallows.md", "---\ntitle: The Shallows\nyear: \"2010\"\n---\n"),
        ("Refs2/Other.md", "---\nstatus: read\nyear: 3\n---\n"),
        ("Daily.md", "no properties\n"),
        ("Templates/Ref.md", "---\nstatus: read\n---\n"),
    ] {
        vault.create(&VaultPath::new(path).unwrap(), text.as_bytes()).unwrap();
    }
    let index = Index::open(&vault, &dirs[1]).unwrap();
    Library { _dirs: dirs, vault, index }
}

impl Library {
    fn rows(&self, base: &str) -> RowSet {
        self.view(base, 0)
    }

    fn view(&self, base: &str, which: usize) -> RowSet {
        View::new(&parse_base(base).unwrap(), which, None).rows(&self.index)
    }
}

fn names(rows: &RowSet) -> Vec<&str> {
    rows.rows.iter().map(|row| row.path.stem()).collect()
}

#[test]
fn in_folder_filter_limits_rows() {
    let rows = library("query-folder").rows("filters: file.inFolder(\"Refs\")");
    assert_eq!(names(&rows), ["Été", "Mind", "Shallows", "Walden"], "a folder that begins alike is another");
    assert_eq!((rows.total, rows.unsupported.len(), rows.columns.len()), (4, 0, 1));
    assert_eq!(rows.columns[0].title, "Nom");
    assert_eq!(rows.rows[0].cells, ["Été".into()]);
}

#[test]
fn property_equals_filter() {
    let library = library("query-equals");
    assert_eq!(names(&library.rows("filters: status == \"read\"")), ["Other", "Walden"], "a template is not listed");
    // The base's filter and the view's add up.
    let base =
        "filters: {and: ['file.inFolder(\"Refs\")']}\nviews:\n  - {name: A}\n  - {name: B, filters: 'year < 1990'}\n";
    assert_eq!(library.view(base, 0).total, 4);
    assert_eq!(names(&library.view(base, 1)), ["Été", "Walden"]);
    assert_eq!(library.view(base, 9).total, 4, "a view that is gone shows what the base keeps");
    assert_eq!(names(&library.rows("filters: file.hasTag(\"mind\")")), ["Mind"]);
    assert_eq!(names(&library.rows("filters: {not: ['file.hasProperty(\"year\")']}")), ["Daily"]);
}

#[test]
fn sort_by_property() {
    let library = library("query-sort");
    let base = |sort: &str| format!("filters: file.inFolder(\"Refs\")\nviews: [{{order: [year], sort: [{sort}]}}]");
    assert_eq!(names(&library.rows(&base("{property: year}"))), ["Walden", "Été", "Mind", "Shallows"]);
    assert_eq!(
        names(&library.rows(&base("{property: note.title, direction: DESC}"))),
        ["Walden", "Shallows", "Mind", "Été"]
    );
    // Asked by the window, in place of the view's.
    let config = parse_base(&base("{property: year}")).unwrap();
    let asked = [BaseSort { property: "file.name".into(), descending: true }];
    assert_eq!(names(&View::new(&config, 0, Some(&asked)).rows(&library.index)), ["Walden", "Shallows", "Mind", "Été"]);
}

#[test]
fn groups_and_limits() {
    let library = library("query-groups");
    let base = |more: &str| {
        format!("filters: file.inFolder(\"Refs\")\nviews: [{{groupBy: {{property: status, direction: ASC}}{more}}}]")
    };
    let rows = library.rows(&base(""));
    let groups: Vec<_> = rows.groups.iter().map(|g| (g.value.text(), g.rows.clone())).collect();
    let wanted = [("read", 0..1), ("Reading", 1..2), ("reading", 2..3), ("", 3..4)];
    assert_eq!(groups, wanted.map(|(name, rows)| (name.to_string(), rows)));
    use Line::{Group, Row};
    assert_eq!(rows.lines("mind"), [Group(2, 1), Row(2)]);
    assert_eq!(rows.lines(" ").len(), 8);
    let rows = library.rows(&base(", limit: 2"));
    assert_eq!((rows.rows.len(), rows.groups.len(), rows.total), (2, 2, 4));
}

#[test]
fn columns_have_titles_and_typed_values() {
    let library = library("query-columns");
    let rows = library.rows(
        "filters: title == \"The Extended Mind\"
formulas:
  name: file.asLink(note[\"title\"])
  odd: price * 2
properties:
  note.authors: {displayName: Authors}
  formula.name: {displayName: Title}
views:
  - {order: [formula.name, authors, note.year, file.folder, file.tags, file.ext, file.mtime, formula.odd, file.ctime]}",
    );
    let titles: Vec<_> = rows.columns.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Title", "Authors", "year", "Dossier", "Tags", "Extension", "Modifiée", "odd", "file.ctime"]);
    let cells = &rows.rows[0].cells;
    assert_eq!(cells[0], "The Extended Mind".into());
    assert_eq!(cells[1], vec!["[[Clark]]".to_string(), "Chalmers".to_string()].into());
    assert_eq!(cells[2], PropertyValue::Number(1998.));
    assert_eq!(
        (&cells[3], &cells[4], &cells[5]),
        (&"Refs".into(), &vec!["mind/body".to_string()].into(), &"md".into())
    );
    assert!(logic::front::is_date(&cells[6].text()), "{:?}", cells[6]);
    assert_eq!(cells[7], PropertyValue::Null);
    assert!(rows.columns[0].opens() && rows.columns[0].property().is_none());
    assert_eq!(rows.columns[1].property(), Some("authors"));
    let value =
        |id: &str, formula: Option<&str>| Unsupported::Value { id: id.into(), formula: formula.map(Into::into) };
    assert_eq!(rows.unsupported, [value("formula.odd", Some("price * 2")), value("file.ctime", None)]);
    // Without a title, the name of the note stands for it.
    let rows =
        library.rows("filters: year == 1945\nformulas: {n: 'file.asLink(title)'}\nviews: [{order: [formula.n]}]");
    assert_eq!(rows.rows[0].cells, ["Été".into()]);
}

#[test]
fn the_library_s_own_list_links_the_file_of_each_source() {
    let mut library = library("query-file");
    let mut made = Vec::new();
    let mut file = |path: &str, text: &str| {
        made.push(VaultPath::new(path).unwrap());
        library.vault.create(&made[made.len() - 1], text.as_bytes()).unwrap();
    };
    file("Refs/files/walden.epub", "x");
    file("Refs/files/walden.pdf", "x");
    file("Refs/files/mind.pdf", "x");
    let mut note =
        |name: &str, rest: &str| file(&format!("Refs/{name}.md"), &format!("---\ncitekey: {name}\n{rest}---\n"));
    note("both", "attachments: [\"[[walden.epub]]\", \"[[walden.pdf]]\"]\n");
    note("earlier", "pdf: \"[[Refs/files/mind.pdf]]\"\nattachments: [\"[[walden.pdf]]\"]\n");
    note("gone", "attachments: [\"[[lost.pdf]]\"]\n");
    note("none", "attachments: []\n");
    let formats = ["pdf".to_string(), "epub".to_string()];
    let base =
        starter_base(&StarterBase { folder: "Refs", fields: &[], statuses: &[], formats: &formats, legacy_pdf: "pdf" });
    library.index.apply(&made).unwrap();
    let rows = library.rows(&base);
    assert_eq!(rows.unsupported, [], "nothing to say about a list Stacks made itself");
    let at = rows.columns.iter().position(|column| column.id == "formula.file").unwrap();
    let cells: Vec<_> = rows.rows.iter().map(|row| (row.path.stem(), row.cells[at].text())).collect();
    let (pdf, mind) = ("[[Refs/files/walden.pdf|PDF]]".to_string(), "[[Refs/files/mind.pdf|PDF]]".to_string());
    assert_eq!(cells, [("both", pdf), ("earlier", mind), ("gone", String::new()), ("none", String::new())]);
    assert_eq!(rows.columns[at].property(), None, "the cell is not typed in");
}

#[test]
fn unknown_expression_is_listed_not_guessed() {
    let library = library("query-unknown");
    let rows = library.rows("filters: {and: ['file.inFolder(\"Refs\")', 'year.isOdd()']}\nviews: [{type: cards}]");
    assert_eq!(rows.total, 4, "it filters nothing");
    assert_eq!(rows.unsupported, [Unsupported::Filter("year.isOdd()".into()), Unsupported::Kind("cards".into())]);
    assert_eq!(library.rows("views: [{type: stacks-batch}]").unsupported, [], "the plugin's own is a table");
}

#[test]
fn rows_follow_the_vault() {
    let mut library = library("query-follow");
    let view = View::new(&parse_base("filters: status == \"read\"").unwrap(), 0, None);
    let daily = VaultPath::new("Daily.md").unwrap();
    library.vault.write(&daily, b"---\nstatus: read\n---\n").unwrap();
    library.index.apply(&[daily]).unwrap();
    assert_eq!(names(&view.rows(&library.index)), ["Daily", "Other", "Walden"]);
}
