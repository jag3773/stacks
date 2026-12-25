//! What the index answers: notes, links, tags, properties, search.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use common::{path, paths, setup, small, write};
use logic::front::PropertyValue;
use store::index::LinkRow;

fn ends(links: &[LinkRow]) -> Vec<(String, usize, String)> {
    links.iter().map(|l| (l.from.to_string(), l.line, l.text.clone())).collect()
}

#[test]
fn notes_are_light_rows() {
    let s = setup("rows");
    let index = s.index();
    let map = index.note(&path("Harbour Map.md")).unwrap();
    assert_eq!((map.title.as_str(), map.disk_name.as_str()), ("Harbour Map", "Harbour Map.md"));
    assert_eq!(
        (&map.tags[..], &map.aliases[..]),
        (&["place", "map/harbour"].map(String::from)[..], &["The Map", "Chart, the"].map(String::from)[..])
    );
    assert!(map.words > 20 && map.size > 100 && map.mtime_ns > 0 && !map.template);
    // The path is composed, the name is the disk's.
    let odd = index.note(&path("R\u{e9}sum\u{e9} NFD.md")).unwrap();
    assert_eq!((odd.disk_name.as_str(), odd.title.as_str()), ("Re\u{301}sume\u{301} NFD.md", "Decomposed"));
    assert_eq!(index.note(&path("BOM.md")).unwrap().tags, ["marked"]);
    assert_eq!(index.note(&path("Broken Front Matter.md")).unwrap().tags, ["light", "broken"]);
    let template = index.note(&path("Templates/Day.md")).unwrap();
    assert!(template.template && template.tags.is_empty() && template.aliases.is_empty());
    let notes = index.notes();
    assert!(notes.contains(&map) && notes.is_sorted_by_key(|n| n.path.clone()));
    assert!(notes.iter().all(|n| !n.path.is_hidden()), "nothing of .trash nor .obsidian");
    let files: Vec<_> = index.files().iter().map(|f| f.path.to_string()).collect();
    assert_eq!(files, ["Journal/tides.csv", "References.base", "harbour.svg"]);
    assert_eq!(paths(&index.folders()), ["Journal", "People", "Projects", "Projects/Archive", "Refs", "Templates"]);
    assert_eq!(
        paths(&index.in_folder(&path("Projects"))),
        [
            "Projects/Archive/Index.md",
            "Projects/Archive/Old Stairs.md",
            "Projects/Fog Bell.md",
            "Projects/Index.md",
            "Projects/Lens Repair.md"
        ]
    );
    assert_eq!(index.in_folder(&path("")).len(), notes.len());
    assert!(index.note(&path("absent.md")).is_none() && index.in_folder(&path("Proj")).is_empty());
}

#[test]
fn links_are_found_both_ways_with_their_line() {
    let s = setup("links");
    let index = s.index();
    let back = ends(&index.backlinks(&path("Projects/Lens Repair.md")));
    let text = |s: &str| s.to_string();
    assert_eq!(
        back,
        [
            (
                text("Lamp Room.md"),
                3,
                text("Twelve steps up from [[Pier]]. See [[Projects/Lens Repair#Parts|the parts]].")
            ),
            (
                text("Projects/Fog Bell.md"),
                7,
                text("The rope is worn. ==Order more.== See [[Lens Repair]] and [[Missing Note]].")
            ),
            (text("Projects/Index.md"), 3, text("- [[Lens Repair]]")),
            (
                text("Welcome.md"),
                5,
                text("Start with [[Harbour Map]], then [[Projects/Lens Repair]] and the [[Keeper|keeper]].")
            ),
        ]
    );
    // By an alias of the front matter, and from a property.
    let keeper: Vec<_> = index.backlinks(&path("Keeper.md")).iter().map(|l| (l.from.to_string(), l.line)).collect();
    assert!(keeper.contains(&("People/Mira Vane.md".into(), 3)), "{keeper:?}");
    let out = index.outgoing(&path("Projects/Fog Bell.md"));
    assert_eq!(
        out.iter().map(|l| l.to.as_ref().map(|p| p.as_str())).collect::<Vec<_>>(),
        [Some("Projects/Lens Repair.md"), None]
    );
    assert_eq!(index.outgoing(&path("Harbour Map.md"))[1].to, Some(path("harbour.svg")));
    assert_eq!(index.backlinks(&path("harbour.svg")).len(), 1);
    // Three notes are called Index: each link goes to its neighbour, and a note is not its own backlink.
    assert!(index.backlinks(&path("Projects/Index.md")).is_empty());
    let lost: Vec<_> = index.unresolved().iter().map(|l| l.target.clone()).collect();
    assert_eq!(lost, ["Missing Note", "Ansel Quill"]);
}

#[test]
fn links_in_code_do_not_count() {
    let s = setup("code");
    let index = s.index();
    let out: Vec<_> = index.outgoing(&path("Code.md")).iter().map(|l| l.target.clone()).collect();
    assert_eq!(out, ["Lamp Room"]);
}

#[test]
fn a_link_follows_the_rules_in_order() {
    let s = small(
        "resolve",
        &[
            ("Note.md", ""),
            ("a/Note.md", ""),
            ("a/b/Note.md", ""),
            ("z/Other.md", "---\naliases: [Note, Nick]\n---\n"),
            ("a/pic.png", ""),
        ],
    );
    let index = s.index();
    let to = |link: &str, from: &str| index.resolve(link, &path(from)).map(|p| p.to_string()).unwrap_or_default();
    assert_eq!(to("Note", "a/b/x.md"), "Note.md", "the very path");
    assert_eq!(to("b/Note", "x.md"), "a/b/Note.md", "the end of a path");
    std::fs::remove_file(s.root.join("Note.md")).unwrap();
    let mut index = s.index();
    index.refresh().unwrap();
    let to = |link: &str, from: &str| index.resolve(link, &path(from)).map(|p| p.to_string()).unwrap_or_default();
    assert_eq!(to("Note.md", "a/b/x.md"), "a/b/Note.md", "the same folder");
    assert_eq!(to("[[Note#h|x]]", "z/x.md"), "a/Note.md", "the shortest path, before an alias");
    assert_eq!(
        (to("nick", "x.md"), to("pic.png", "x.md"), to("Nobody", "x.md")),
        ("z/Other.md".into(), "a/pic.png".into(), "".into())
    );
}

#[test]
fn tags_and_properties_are_counted() {
    let s = setup("tags");
    let index = s.index();
    let tags = index.tags();
    let count = |tag: &str| tags.iter().find(|(t, _)| t == tag).map(|(_, n)| *n);
    assert_eq!((count("place"), count("weather"), count("people"), count("daily")), (Some(3), Some(2), Some(2), None));
    assert_eq!(paths(&index.with_tag("#MAP")), ["Harbour Map.md"], "a tag holds those inside it");
    let status = index.with_property("status");
    assert_eq!(
        status.iter().map(|(p, v)| (p.as_str(), v.text())).collect::<Vec<_>>(),
        [
            ("Projects/Archive/Old Stairs.md", "done".into()),
            ("Projects/Fog Bell.md", "waiting".into()),
            ("Projects/Lens Repair.md", "active".to_string()),
        ]
    );
    let names = index.property_names();
    let at = |name: &str| names.iter().position(|n| n == name).unwrap_or_else(|| panic!("{name} in {names:?}"));
    assert!(at("tags") < at("status"), "the most used first: {names:?}");
    assert_eq!(names.iter().filter(|n| *n == "status").count(), 1);
    // Typed as they were read from the file.
    for note in index.notes().iter().filter(|n| !n.template) {
        let text = s.vault.read_text(&note.path).unwrap();
        assert_eq!(index.properties(&note.path), logic::front::properties(&text), "{}", note.path);
    }
    let book = index.properties(&path("Refs/quill1902light.md"));
    assert!(book.contains(&("isbn".into(), PropertyValue::Text("0306406152".into()))));
    assert!(book.contains(&("year".into(), PropertyValue::Number(1902.))));
}

#[test]
fn search_finds_words_whatever_their_case_and_accents() {
    let s = setup("search");
    write(&s.root, "Genesis.md", "# Genesis\n\n起初神创造天地。\n\nព្រះបង្កើតផ្ទៃមេឃ\n\nपरमेश्वर ने आकाश\n");
    let index = s.index();
    let found = |query: &str| index.search(query, 50).iter().map(|h| h.path.to_string()).collect::<Vec<_>>();
    // The title first, then the texts; every word is wanted, and a word may be only begun.
    assert_eq!(found("lens rep")[0], "Projects/Lens Repair.md");
    assert_eq!(found("creme brulee"), ["Caf\u{e9} Hours.md"]);
    assert_eq!(found("CAFÉ hours")[0], "Caf\u{e9} Hours.md");
    assert_eq!(found("chart, the")[0], "Harbour Map.md", "by an alias");
    assert!(found("lens zebra").is_empty() && found("").is_empty() && found("-- *").is_empty());
    // Quotes and operators are only text.
    for odd in ["\"", "a\"b", "NOT", "lens AND", "(lens", "lens*", "title:lens", "^lens"] {
        index.search(odd, 5);
    }
    assert!(found("title:zebra").is_empty());
    // Scripts without spaces, and vowel signs.
    assert_eq!(found("创造"), ["Genesis.md"]);
    assert!(found("造创").is_empty());
    assert_eq!(found("បង្កើត"), ["Genesis.md"]);
    assert_eq!(found("परमेश्वर"), ["Genesis.md"]);
    assert_eq!(found("маяк"), ["Русский.md"]);
    let hits = index.search("brass", 50);
    let shed = hits.iter().find(|h| h.path == path("Boat Shed.md")).unwrap();
    assert_eq!(shed.snippet, "key: brass   # not the iron one");
    assert_eq!(index.search("brulee", 1)[0].snippet, "Open at eight, says [[Keeper]]. Crème brûlée on Sundays. #café");
    assert_eq!(index.search("the", 3).len(), 3);
}

#[test]
fn properties_are_given_only_for_the_state_the_index_read() {
    let s = small("state", &[("a.md", "---\nyear: 1902\ntags: [x]\n---\n"), ("Templates/t.md", "---\na: 1\n---\n")]);
    let index = s.index();
    let (a, template) = (path("a.md"), path("Templates/t.md"));
    let state = s.vault.stamp(&a).unwrap();
    assert_eq!(index.properties_at(&a, &state), Some(index.properties(&a)));
    assert_eq!(index.properties(&a).len(), 2);
    assert_eq!(index.properties_at(&template, &s.vault.stamp(&template).unwrap()), None, "the index keeps none");
    assert_eq!(index.properties_at(&path("no.md"), &state), None);
    write(&s.root, "a.md", "---\nyear: 1903 # changed\n---\n");
    assert_eq!(index.properties_at(&a, &s.vault.stamp(&a).unwrap()), None, "the file changed since");
}

#[test]
fn files_are_found_by_their_name_whatever_its_case_and_accents() {
    let s = small("called", &[("b/Caf\u{e9}.pdf", ""), ("CAFE\u{301}.pdf", ""), ("caf\u{e9}.md", "")]);
    let index = s.index();
    assert_eq!(paths(&index.called("cafe\u{301}.PDF")), ["CAF\u{c9}.pdf", "b/Caf\u{e9}.pdf"]);
    assert!(index.called("other.pdf").is_empty() && index.called("").is_empty());
}
