//! Reading BibTeX and BibLaTeX. Ported from the plugin's `importers.test.ts`.

use library::{
    importers::{
        Importer, Parsed,
        bibtex::{Bibtex, bib_files, bib_name, bib_names, decode_latex, parse_bibtex},
    },
    names::PersonName,
};
use logic::lang::in_english;

#[test]
fn latex_accents_symbols_commands_and_braces() {
    for (latex, text) in [
        (
            r#"Caf\'e cr\`eme, {\"o}, \"{u}ber, \c{c}a, \v{S}koda, Mont\'{\i}a, \'\i"#,
            "Café crème, ö, über, ça, Škoda, Montía, í",
        ),
        (r#"Stra\ss{}e and \o{}re, {\AA}ngstr\"om, \l\'od\'z"#, "Straße and øre, Ångström, łódź"),
        (r"The {NASA} \emph{Mission} to \textbf{Mars}", "The NASA Mission to Mars"),
        (r"pp.~1--10 --- ``quoted'' \& 50\% \$5", "pp. 1–10 — “quoted” & 50% $5"),
        (r"$E=mc^2$ and \unknown{kept} \relax done", "E=mc^2 and kept done"),
        (r"Erd\H{o}s and \u{g}", "Erdős and ğ"),
        (r"\href{http://x}{the link}", "the link"),
    ] {
        assert_eq!(decode_latex(latex), text);
    }
}

/// A name from its parts, empty ones left out: given, particle, family, suffix.
fn person(given: &str, particle: &str, family: &str, suffix: &str) -> PersonName {
    let part = |s: &str| (!s.is_empty()).then(|| s.to_string());
    PersonName {
        given: part(given),
        particle: part(particle),
        family: part(family),
        suffix: part(suffix),
        literal: None,
    }
}

#[test]
fn names_split_into_first_von_last_and_jr() {
    for (written, name) in [
        ("Jane Doe", person("Jane", "", "Doe", "")),
        ("Doe, Jane", person("Jane", "", "Doe", "")),
        ("Ludwig van Beethoven", person("Ludwig", "van", "Beethoven", "")),
        ("van Beethoven, Ludwig", person("Ludwig", "van", "Beethoven", "")),
        ("Jean de La Fontaine", person("Jean", "de", "La Fontaine", "")),
        ("King, Jr., Martin Luther", person("Martin Luther", "", "King", "Jr.")),
        ("{World Health Organization}", PersonName::literal("World Health Organization")),
        (r"Garc{\'i}a M{\'a}rquez, Gabriel", person("Gabriel", "", "García Márquez", "")),
        (r"{\'E}mile Zola", person("Émile", "", "Zola", "")),
        ("Plato", PersonName::literal("Plato")),
    ] {
        assert_eq!(bib_name(written), Some(name), "{written}");
    }
    let (names, others) = bib_names("Doe, Jane and {Barnes and Noble} AND Smith, J. and others");
    let expected =
        [person("Jane", "", "Doe", ""), PersonName::literal("Barnes and Noble"), person("J.", "", "Smith", "")];
    assert_eq!(names, expected);
    assert!(others);
    for nothing in ["", ",", " , ", "{}", "others", "~", r"\-"] {
        assert_eq!(bib_name(nothing), None, "{nothing:?}");
    }
}

#[test]
fn entries_macros_fields_and_diagnostics() {
    let file = include_bytes!("fixtures/importers/library.bib");
    let Parsed { records, diagnostics, .. } = in_english(|| Bibtex.parse(file)).unwrap();
    let labels: Vec<&str> = records.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["doe2020", "roe1999", "after2002", "odd", "line 57", "macro2003"]);
    let [doe, roe, after, odd, keyless, macros] = &records[..] else { panic!() };
    assert_eq!(doe.data.kind, "article");
    assert_eq!(doe.data.title, "The NASA Study of Café Culture: A Second Look");
    assert_eq!(doe.data.authors, ["Jane Doe", "Ludwig van Beethoven", "World Health Organization"]);
    assert_eq!(doe.data.names.authors[2], Some(PersonName::literal("World Health Organization")));
    assert_eq!(doe.data.journal.as_deref(), Some("Journal of Things"));
    assert_eq!(doe.data.date.as_deref(), Some("2020-05-04"));
    assert_eq!(doe.data.issue.as_deref(), Some("3"));
    assert_eq!(doe.data.pages.as_deref(), Some("1-10"));
    assert_eq!(doe.data.doi.as_deref(), Some("10.1000/abc_def"), "taken as written");
    assert_eq!(doe.data.url.as_deref(), Some("https://example.com/a_b?x=1%20"));
    assert_eq!(doe.data.accessed.as_deref(), Some("2024-01-02"));
    assert_eq!(doe.data.language.as_deref(), Some("english"));
    assert_eq!(doe.tags.iter().map(|t| t.tag.as_str()).collect::<Vec<_>>(), ["climate", "policy"]);
    assert_eq!(doe.attachments, ["papers/doe2020.pdf", r"C:\Users\x\scan.pdf"]);
    assert_eq!(doe.notes, ["Read twice."]);
    assert_eq!(doe.unmapped, ["shorttitle"]);
    assert_eq!(doe.source_type, "@article");

    assert_eq!(roe.data.kind, "paper");
    assert_eq!(roe.data.authors, ["Rick Roe", "Mary de la Cruz"]);
    assert_eq!(roe.data.journal.as_deref(), Some("Proceedings of the Meeting"), "macros joined with #");
    assert_eq!(roe.data.date.as_deref(), Some("1999-03"), "the macro of a month");
    assert_eq!(roe.data.place.as_deref(), Some("Paris"));

    assert_eq!(after.data.isbn.as_deref(), Some("9780143128373"));
    assert_eq!(after.data.url.as_deref(), Some("https://example.com/book"), "an address in howpublished");
    assert_eq!(odd.data.kind, "document");
    assert_eq!(odd.data.url.as_deref(), Some("https://arxiv.org/abs/2303.08774"));
    assert_eq!(keyless.citekey, None);
    assert_eq!(keyless.data.title, "No Key Here");
    assert_eq!(macros.data.title, "Uses an undefinednomacro");

    let problems: Vec<String> = diagnostics.iter().map(|d| format!("{}: {}", d.record, d.problem)).collect();
    for problem in [
        "@book on line 35: a brace opened on line 36 isn't closed; skipped",
        "doe2020: key used by an earlier entry; the one on line 47 is skipped",
        "odd: entry type @thingamajig imported as a document",
        "odd: year \"20xx\" can't be read",
        "line 57: no citekey; one is made from the pattern in settings",
        "macro2003: undefined macro \"nomacro\" in title, kept as text",
    ] {
        assert!(problems.iter().any(|p| p == problem), "{problem}\n{problems:#?}");
    }
    assert!(!problems.iter().any(|p| p.contains("example.com")), "an @ in a comment starts no entry");
}

#[test]
fn an_entry_open_at_the_end_and_entries_in_parentheses() {
    let text = "@article(paren2000, title = {Parens}, year = 2000)\n@book{open,\n  title = {Never closed}\n";
    let r = in_english(|| parse_bibtex(text));
    assert_eq!(r.records.iter().map(|r| r.citekey.as_deref()).collect::<Vec<_>>(), [Some("paren2000")]);
    assert!(r.diagnostics[0].problem.ends_with("isn't closed; skipped"));
    assert!(parse_bibtex("").records.is_empty());
    assert!(parse_bibtex("Just text, no entries.").records.is_empty());
}

#[test]
fn file_fields_of_jabref_mendeley_and_bare_paths() {
    for (field, paths) in [
        ("/Users/x/Zotero/storage/ABCD1234/paper.pdf", &["/Users/x/Zotero/storage/ABCD1234/paper.pdf"][..]),
        (r":C\:/Users/x/paper.pdf:pdf", &["C:/Users/x/paper.pdf"]),
        ("a.pdf;b.pdf", &["a.pdf", "b.pdf"]),
        (r"C:\papers\a.pdf", &[r"C:\papers\a.pdf"]),
    ] {
        assert_eq!(bib_files(field), paths);
    }
}
