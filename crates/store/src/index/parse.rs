//! What the index keeps of a note's text. The reading itself is `logic::markdown` and `logic::front`: there
//! is no parser here. A change to what this keeps moves `schema::VERSION`.

use std::collections::HashSet;

use logic::{
    front::{self, PropertyValue},
    markdown,
};
use platform::atomic::name_key;
use unicode_segmentation::UnicodeSegmentation;

/// Longest text kept of a line that holds a link, in characters.
const LINE: usize = 240;

/// A link as the note writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Written {
    pub line: usize,
    pub text: String,
    pub target: String,
    pub anchor: Option<String>,
    pub embed: bool,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Parsed {
    pub title: String,
    pub words: usize,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub links: Vec<Written>,
    pub properties: Vec<(String, PropertyValue)>,
}

/// Reads a note called `stem`. What a template writes is not its own: it only has a title and words.
pub(super) fn parse(text: &str, stem: &str, template: bool) -> Parsed {
    // A byte-order mark would hide the front matter behind it.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let meta = markdown::front_matter(text);
    let first = text[meta..].lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
    let title = first.trim().strip_prefix("# ").map(str::trim).filter(|title| !title.is_empty()).unwrap_or(stem);
    let mut parsed = Parsed { title: title.to_string(), words: text.unicode_words().count(), ..Parsed::default() };
    if template {
        return parsed;
    }
    parsed.properties = front::properties(text);
    parsed.aliases = markdown::aliases(text);
    let reading = markdown::read(text);
    let mut tags = Tags::default();
    markdown::front_tags(text).iter().for_each(|tag| tags.add(tag));
    reading.tags.into_iter().for_each(|tag| tags.add(text[tag].trim_start_matches('#')));
    parsed.tags = tags.list;
    let (mut line, mut at) = (1, 0);
    for link in reading.references {
        line += text[at..link.range.start].matches('\n').count();
        at = link.range.start;
        parsed.links.push(Written {
            line,
            text: shortened(text, at),
            target: link.target.into_owned(),
            anchor: link.anchor.map(|anchor| anchor.into_owned()),
            embed: link.embed,
        });
    }
    parsed
}

/// The tags of a note, once each whatever their case, as first written.
#[derive(Default)]
struct Tags {
    list: Vec<String>,
    known: HashSet<String>,
}

impl Tags {
    fn add(&mut self, tag: &str) {
        if !tag.is_empty() && self.known.insert(name_key(tag)) {
            self.list.push(tag.to_string());
        }
    }
}

/// The line of byte `at`, where a link starts, cut around it when it is long.
fn shortened(text: &str, at: usize) -> String {
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let line = text[start..].lines().next().unwrap_or_default();
    let at = at - start;
    let line_start = line.len() - line.trim_start().len();
    let trimmed = line.trim();
    if trimmed.chars().count() <= LINE {
        return trimmed.to_string();
    }
    let before = trimmed[..at.saturating_sub(line_start)].chars().count();
    let start = before.saturating_sub(LINE / 3);
    let part: String = trimmed.chars().skip(start).take(LINE).collect();
    let cut = start + LINE < trimmed.chars().count();
    format!("{}{}{}", if start > 0 { "…" } else { "" }, part.trim(), if cut { "…" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(text: &str) -> Vec<(usize, String)> {
        parse(text, "x", false).links.into_iter().map(|l| (l.line, l.target)).collect()
    }

    #[test]
    fn links_keep_their_line_and_what_they_say() {
        let text =
            "---\nauthor: \"[[Ada]]\"\n---\n# T\r\nsee [[B#Part|b]] and ![[c.png]]\n```\n[[no]]\n```\n`[[no]]` [[D]]\n";
        let parsed = parse(text, "x", false);
        assert_eq!(targets(text), [(2, "Ada".into()), (5, "B".into()), (5, "c.png".into()), (9, "D".into())]);
        assert_eq!(parsed.links[1].anchor.as_deref(), Some("Part"));
        assert!(parsed.links[2].embed && !parsed.links[1].embed);
        assert_eq!(parsed.links[1].text, "see [[B#Part|b]] and ![[c.png]]");
        assert_eq!(
            targets("| [[Note\\|alias]] |\n![](img/a%20b.png)\n![](https://x.org/a.png)"),
            [(1, "Note".into()), (2, "img/a b.png".into())]
        );
        let text = "[t](../a/b.md#Part) [[#Here]]\n~~~\n[[no]]\n~~~\n%%\n[[no]]\n%%\n![](a.png) ![](b.png)";
        let links = parse(text, "x", false).links;
        assert_eq!((links[0].target.as_str(), links[0].anchor.as_deref()), ("../a/b.md", Some("Part")));
        assert_eq!((links[1].target.as_str(), links[1].anchor.as_deref()), ("", Some("Here")));
        assert_eq!((links[2].line, links[3].target.as_str(), links.len()), (8, "b.png", 4));
    }

    #[test]
    fn a_long_line_is_cut_around_its_link() {
        let line = format!("{} [[Cible]] {}", "é".repeat(500), "à".repeat(500));
        let text = &parse(&line, "x", false).links[0].text;
        assert!(text.contains("[[Cible]]") && text.chars().count() <= LINE + 2, "{text}");
        assert!(text.starts_with('…') && text.ends_with('…'));
    }

    #[test]
    fn tags_and_aliases_come_from_every_form() {
        let of = |front: &str| parse(&format!("---\n{front}\n---\n"), "x", false);
        for front in ["tags: [a, B/c]", "tags: a, B/c", "tags: a B/c", "Tags:\n  - a\n  - '#B/c'", "tag: [a,\n B/c]"] {
            assert_eq!(of(front).tags, ["a", "B/c"], "{front}");
        }
        assert_eq!(of("aliases: One name, Two").aliases, ["One name", "Two"]);
        assert_eq!(of("alias: One name").aliases, ["One name"]);
        // Invalid YAML (a key twice): the line is still read.
        assert_eq!(of("tags: [a, b]\nx: 1\nx: 2").tags, ["a", "b"]);
        assert_eq!(parse("\u{feff}---\ntags: a\n---\n#A et #Été `#code`\n# Titre", "x", false).tags, ["a", "Été"]);
    }

    #[test]
    fn a_title_is_the_heading_at_the_top_or_the_name() {
        let title = |text: &str| parse(text, "stem", false).title;
        assert_eq!(title("---\na: 1\n---\n\n# The top \r\ntext"), "The top");
        assert_eq!((title("text\n# Later"), title(""), title("## Second"), title("# ")), {
            let stem = || "stem".to_string();
            (stem(), stem(), stem(), stem())
        });
        let template = parse("---\ntags: a\n---\n# T\n[[x]] #b", "x", true);
        assert!(template.tags.is_empty() && template.links.is_empty() && template.properties.is_empty());
        assert_eq!(template.title, "T");
    }
}
