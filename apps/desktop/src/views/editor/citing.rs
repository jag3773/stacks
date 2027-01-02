use super::*;
use ::library::{
    citations::insertion,
    cite::{CiteChoice, append_to_pandoc},
    settings::CiteFormat,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Citable {
    pub key: String,
    pub title: String,
    pub authors: String,
    pub year: String,
    pub link: String,
}

impl Citable {
    pub fn choice(&self, locator: Option<String>) -> CiteChoice {
        CiteChoice { key: self.key.clone(), link: Some(self.link.clone()), locator }
    }

    pub fn label(&self) -> &str {
        if self.title.is_empty() { &self.key } else { &self.title }
    }

    pub fn detail(&self) -> String {
        let mut names = self.authors.split(", ");
        let first = names.next().unwrap_or_default();
        let authors = if names.count() > 1 { format!("{first} et al.") } else { self.authors.clone() };
        [authors.as_str(), &self.year].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
    }

    pub fn detail_or_key(&self) -> String {
        Some(self.detail()).filter(|detail| !detail.is_empty()).unwrap_or_else(|| self.key.clone())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cited {
    pub query: String,
    pub sources: Vec<Citable>,
    pub format: CiteFormat,
    pub ask: bool,
}

struct Typed {
    open: usize,
    query: usize,
    first: bool,
    close: Option<usize>,
}

fn typed(line: &str, at: usize) -> Option<Typed> {
    let open = line[..at].rfind('[')?;
    let inside = &line[open + 1..at];
    let part = inside.rfind(';').map_or(0, |semicolon| semicolon + 1);
    let word = inside[part..].trim_start().strip_prefix('@')?;
    if word.contains([']', ',']) {
        return None;
    }
    let close = line[at..].find(['[', ']']).map(|n| at + n).filter(|n| line[*n..].starts_with(']'));
    Some(Typed { open, query: at - word.len(), first: part == 0, close })
}

fn written(line: &str, at: usize, choices: &[CiteChoice], format: CiteFormat, typing: bool) -> (Range<usize>, String) {
    let Some(typed) = typed(line, at).filter(|typed| typing || typed.query == at) else {
        let put = insertion(line, at, choices, format);
        return (put.at..put.at + put.replaced, put.text);
    };
    let ends = typed.close.is_none_or(|close| line[at..close].trim().is_empty());
    let end = typed.close.filter(|_| ends).map_or(at, |close| close + 1);
    if !ends {
        return (typed.query - 1..at, append_to_pandoc(choices)[2..].to_string());
    }
    if typed.first {
        let rest = format!("{}{}", &line[..typed.open], &line[end..]);
        return (typed.open..end, insertion(&rest, typed.open, choices, format).text);
    }
    let before = line[..typed.query - 1].trim_end().len() - 1;
    let joined = if format == CiteFormat::Wikilink { CiteFormat::Pandoc } else { format };
    let put = insertion(&format!("{}]", &line[..before]), before, choices, joined);
    (before..end, put.text)
}

impl Editor {
    pub fn cite_query(&self) -> Option<&str> {
        if !self.sel.is_empty() || !self.more.is_empty() || self.vim_commands() {
            return None;
        }
        let line = self.line_range(self.cursor());
        let at = self.cursor() - line.start;
        let typed = typed(&self.content[line.clone()], at)?;
        (!self.in_code(line.start)).then(|| &self.content[line.start + typed.query..self.cursor()])
    }

    pub fn set_cited(&mut self, cited: Cited, cx: &mut Context<Self>) {
        self.cited = Some(cited);
        cx.notify();
    }

    pub(super) fn sources(&self, c: usize) -> Option<(usize, Vec<Choice<'_>>)> {
        let query = self.cite_query()?;
        let found = self.cited.as_ref().filter(|cited| cited.query == query);
        let sources = found.iter().flat_map(|cited| cited.sources.iter().map(Choice::Source));
        Some((c - query.len(), sources.collect()))
    }

    pub(super) fn choose_source(&mut self, source: Citable, cx: &mut Context<Self>) {
        match self.cited.as_ref() {
            Some(cited) if cited.ask => cx.emit(EditorEvent::Locate(source)),
            Some(cited) => self.cite(&[source.choice(None)], cited.format, true, cx),
            None => {}
        }
    }

    pub fn cite(&mut self, choices: &[CiteChoice], format: CiteFormat, typing: bool, cx: &mut Context<Self>) {
        if choices.is_empty() {
            return;
        }
        self.cited = None;
        let at = self.cursor();
        let line = self.line_range(at);
        let (range, text) = match self.sel.is_empty() {
            true => {
                let (range, text) = written(&self.content[line.clone()], at - line.start, choices, format, typing);
                (range.start + line.start..range.end + line.start, text)
            }
            false => (self.sel.clone(), ::library::cite::format_cite(choices, format)),
        };
        let text = self.in_cell(text, at);
        self.push_undo(true);
        self.held = true;
        self.edit(range, &text, cx);
        self.held = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cite(line: &str, format: CiteFormat, typing: bool) -> String {
        let at = line.find('|').unwrap();
        let line = line.replacen('|', "", 1);
        let source = CiteChoice { key: "b2".into(), link: Some("Refs/b2".into()), locator: Some("12".into()) };
        let (range, text) = written(&line, at, &[source], format, typing);
        format!("{}{text}|{}", &line[..range.start], &line[range.end..])
    }

    #[test]
    fn what_is_typed_gives_way_to_the_citation() {
        use CiteFormat::*;
        for (line, format, expected) in [
            ("See [@qui|", Pandoc, "See [@b2, p. 12]|"),
            ("See [@qui|] here", Pandoc, "See [@b2, p. 12]| here"),
            ("See [@quiet harb| then", Pandoc, "See [@b2, p. 12]| then"),
            ("See [@qui|]", Wikilink, "See [[Refs/b2|b2]], p. 12|"),
            ("See [@qui|]", Both, "See [@b2, p. 12] [[Refs/b2|b2]]|"),
            ("See [@a; @qui|]", Pandoc, "See [@a; @b2, p. 12]|"),
            ("See [@a, p. 3; @qui|", Pandoc, "See [@a, p. 3; @b2, p. 12]|"),
            ("See [@a; @qui|]", Both, "See [@a; @b2, p. 12] [[Refs/b2|b2]]|"),
            ("See [@a; @qui|]", Wikilink, "See [@a; @b2, p. 12]|"),
            ("See [@qui|; @a]", Pandoc, "See [@b2, p. 12|; @a]"),
            ("See [@a][@|]", Pandoc, "See [@a][@b2, p. 12]|"),
        ] {
            assert_eq!(cite(line, format, true), expected, "{line} {format:?}");
        }
    }

    #[test]
    fn with_nothing_typed_it_is_a_new_one_or_one_more() {
        use CiteFormat::*;
        for (line, format, expected) in [
            ("See |here", Pandoc, "See [@b2, p. 12]|here"),
            ("See [@|", Pandoc, "See [@b2, p. 12]|"),
            ("See [@a|] here", Pandoc, "See [@a; @b2, p. 12]| here"),
            ("See [@a, p. 3|] here", Both, "See [@a, p. 3; @b2, p. 12] [[Refs/b2|b2]]| here"),
        ] {
            assert_eq!(cite(line, format, false), expected, "{line} {format:?}");
        }
    }
}
