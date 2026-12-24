//! What the index keeps of a note's text. The reading itself is `logic::markdown` and `logic::front`: there
//! is no parser here. A change to what this keeps moves `schema::VERSION`.

use logic::{
    front::{self, PropertyValue},
    markdown::{self, CODE, Link, WikiLink},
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
    let mut tags = Tags::default();
    for item in listed(&parsed.properties, text, ["tags", "tag"], &[',', ' ']) {
        tags.add(item.trim_start_matches('#'));
    }
    parsed.aliases = listed(&parsed.properties, text, ["aliases", "alias"], &[',']);
    // A property links as the text does.
    for (at, line) in text[..meta].lines().enumerate() {
        links(line, at + 1, &mut parsed.links, None);
    }
    let above = text[..meta].matches('\n').count();
    for (at, line) in markdown::walk(&text[meta..]).enumerate().filter(|(_, line)| line.outside()) {
        links(line.text.trim_end(), above + at + 1, &mut parsed.links, Some(&mut tags));
    }
    parsed.tags = tags.0;
    parsed
}

/// The tags of a note, once each whatever their case, as first written.
#[derive(Default)]
struct Tags(Vec<String>);

impl Tags {
    fn add(&mut self, tag: &str) {
        if !tag.is_empty() && !self.0.iter().any(|known| name_key(known) == name_key(tag)) {
            self.0.push(tag.to_string());
        }
    }
}

/// The items of a property known under several names, in any case. A plain text is cut at `cuts`. When the
/// block is not valid YAML, the line of the key is still read on its own.
fn listed(properties: &[(String, PropertyValue)], text: &str, keys: [&str; 2], cuts: &[char]) -> Vec<String> {
    let found = properties.iter().filter(|(key, _)| keys.iter().any(|k| key.eq_ignore_ascii_case(k)));
    let mut items: Vec<String> = found
        .flat_map(|(_, value)| match value {
            PropertyValue::List(items) => items.clone(),
            other => other.text().split(cuts).map(String::from).collect(),
        })
        .collect();
    if properties.is_empty() {
        items = keys.iter().flat_map(|key| markdown::front_values(text, key)).collect();
    }
    items.into_iter().map(|item| item.trim().to_string()).filter(|item| !item.is_empty()).collect()
}

/// The links and tags of a line outside code.
fn links(line: &str, number: usize, found: &mut Vec<Written>, mut tags: Option<&mut Tags>) {
    if !line.contains(['[', '#']) {
        return;
    }
    let flags = if line.contains('`') { markdown::flags(line, 0) } else { Vec::new() };
    let in_code = |at: usize| flags.get(at).is_some_and(|f| f & CODE != 0);
    for (range, link) in markdown::links(line) {
        if in_code(range.start) {
            continue;
        }
        let written = &line[range.clone()];
        match link {
            Link::Tag(_) => {
                if let Some(tags) = tags.as_deref_mut() {
                    tags.add(written.trim_start_matches('#'));
                }
            }
            Link::Wiki(_) => {
                let Some(inner) = written.strip_prefix("[[").and_then(|w| w.strip_suffix("]]")) else { continue };
                let link = WikiLink::parse(inner);
                found.push(Written {
                    line: number,
                    text: shortened(line, range.start),
                    // In a table the bar before the alias is written `\|`.
                    target: link.target().trim_end_matches('\\').to_string(),
                    anchor: link.anchor().map(|anchor| anchor.trim_end_matches('\\').to_string()),
                    embed: line[..range.start].ends_with('!'),
                });
            }
            _ => {}
        }
    }
    // `![](picture.png)` shows a file of the vault as `![[picture.png]]` does.
    if let Some((range, path)) = markdown::image(line)
        && !line[range.start..].starts_with("![[")
        && !markdown::is_url(&path)
        && !in_code(range.start)
    {
        let text = shortened(line, range.start);
        found.push(Written { line: number, text, target: path, anchor: None, embed: true });
    }
}

/// The line, cut around the link at byte `at` when it is long.
fn shortened(line: &str, at: usize) -> String {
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
