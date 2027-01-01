#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WikiLink<'a> {
    pub to: &'a str,
    pub name: &'a str,
    pub anchor: Option<&'a str>,
    pub alias: Option<&'a str>,
    pub escaped: bool,
}

impl<'a> WikiLink<'a> {
    pub fn parse(inner: &'a str) -> Self {
        let (to, alias) = inner.split_once('|').map_or((inner, None), |(t, a)| (t, Some(a)));
        let bare = to.strip_suffix('\\').filter(|_| alias.is_some());
        let (to, escaped) = (bare.unwrap_or(to), bare.is_some());
        let (name, anchor) = to.split_once('#').map_or((to, None), |(n, a)| (n, Some(a)));
        WikiLink { to, name, anchor, alias, escaped }
    }

    pub fn target(&self) -> &'a str {
        self.name.trim()
    }

    pub fn anchor(&self) -> Option<&'a str> {
        self.anchor.map(str::trim)
    }

    pub fn with(&self, name: &str, anchor: Option<&str>) -> String {
        let lead = &self.name[..self.name.len() - self.name.trim_start().len()];
        let tail = &self.name[lead.len() + self.target().len()..];
        let mut out = format!("{lead}{name}{tail}");
        for (mark, part) in [("#", anchor), (if self.escaped { "\\|" } else { "|" }, self.alias)] {
            if let Some(part) = part {
                out.push_str(mark);
                out.push_str(part);
            }
        }
        out
    }
}

pub(super) fn wiki_len(rest: &str) -> Option<usize> {
    let inner = &rest[2..];
    let name = inner.find(['|', '[', ']'])?;
    let close = match inner.as_bytes()[name] {
        b'|' => name + inner[name..].find("]]")?,
        _ => name,
    };
    let link = WikiLink::parse(&inner[..close]);
    let named = !link.target().is_empty() || link.anchor().is_some_and(|anchor| !anchor.is_empty());
    (inner[close..].starts_with("]]") && !inner[name..close].contains("[[") && named).then_some(close + 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_target_anchor_and_alias() {
        let w = WikiLink::parse(" Note # Un titre | alias ");
        assert_eq!((w.target(), w.anchor(), w.alias), ("Note", Some("Un titre"), Some(" alias ")));
        assert_eq!(WikiLink::parse("Note").anchor, None);
        assert_eq!(WikiLink::parse("a|b#c").anchor, None);
        assert_eq!(WikiLink::parse("a#b|c").to, "a#b");
        assert_eq!(WikiLink::parse("").target(), "");
        assert_eq!(WikiLink::parse("#^id").target(), "");
        assert_eq!(WikiLink::parse("日本#é|😀").anchor(), Some("é"));
        assert_eq!(WikiLink::parse(" a #b|c").with("Z", Some("y")), " Z #y|c");
        assert_eq!(WikiLink::parse("a").with("Z", None), "Z");
        assert_eq!(WikiLink::parse("  ").with("Z", None), "  Z");
    }

    #[test]
    fn the_bar_of_a_table_is_not_in_the_name() {
        let w = WikiLink::parse("Note#Part\\|shown");
        assert_eq!((w.target(), w.anchor(), w.alias), ("Note", Some("Part"), Some("shown")));
        assert_eq!(w.with("Other", w.anchor), "Other#Part\\|shown");
    }

    #[test]
    fn a_link_is_closed_and_names_something() {
        for (text, len) in [("[[a]] [[b]]", 5), ("[[#H]]", 6), ("[[a|[1]]]", 8), ("[[é/b.md#c|d]]x", 15)] {
            assert_eq!(wiki_len(text), Some(len), "{text}");
        }
        for text in [
            "[[",
            "[[a",
            "[[a]",
            "[[a|b",
            "[[]]",
            "[[ ]]",
            "[[#]]",
            "[[|b]]",
            "[[a [[b]]",
            "[[a|b [[c]]",
            "[[1,2],[3,4]]",
        ] {
            assert_eq!(wiki_len(text), None, "{text}");
        }
    }
}
