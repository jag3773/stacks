//! Citing while writing: `[@` at the cursor asks for the sources that answer what follows, and the one chosen
//! becomes a citation. The editor knows no library: the shell looks (`shell/library_cite.rs`) and gives the answer.

use super::*;
use ::library::{
    citations::insertion,
    cite::{CiteChoice, append_to_pandoc},
    settings::CiteFormat,
};

/// A source that can be cited from the note.
#[derive(Clone, Debug, PartialEq)]
pub struct Citable {
    pub key: String,
    pub title: String,
    pub authors: String,
    pub year: String,
    /// What a link of the note writes to reach it.
    pub link: String,
}

impl Citable {
    pub fn choice(&self, locator: Option<String>) -> CiteChoice {
        CiteChoice { key: self.key.clone(), link: Some(self.link.clone()), locator }
    }

    pub fn label(&self) -> &str {
        if self.title.is_empty() { &self.key } else { &self.title }
    }

    /// `Quist, 2020`, or `Quist et al., 2020` from three authors on.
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

/// The answer to what is typed after `[@`, and how a source chosen in it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Cited {
    pub query: String,
    pub sources: Vec<Citable>,
    pub format: CiteFormat,
    /// A page is asked for before anything is written.
    pub ask: bool,
}

/// A source being typed in a citation of a line. All places are in bytes of the line.
struct Typed {
    /// The bracket.
    open: usize,
    /// After the `@`.
    query: usize,
    /// No source comes before it in the brackets.
    first: bool,
    /// The closing bracket, when there is one.
    close: Option<usize>,
}

fn typed(line: &str, at: usize) -> Option<Typed> {
    let open = line[..at].rfind('[')?;
    let inside = &line[open + 1..at];
    let part = inside.rfind(';').map_or(0, |semicolon| semicolon + 1);
    let word = inside[part..].trim_start().strip_prefix('@')?;
    // A comma ends the key: what follows is a page.
    if word.contains([']', ',']) {
        return None;
    }
    let close = line[at..].find(['[', ']']).map(|n| at + n).filter(|n| line[*n..].starts_with(']'));
    Some(Typed { open, query: at - word.len(), first: part == 0, close })
}

/// What of `line` the sources replace, and by what, the cursor being at `at`. `typing`: they were chosen for what is
/// typed there, which gives way; if not, a key that is there stays, and they join it.
fn written(line: &str, at: usize, choices: &[CiteChoice], format: CiteFormat, typing: bool) -> (Range<usize>, String) {
    let Some(typed) = typed(line, at).filter(|typed| typing || typed.query == at) else {
        let put = insertion(line, at, choices, format);
        return (put.at..put.at + put.replaced, put.text);
    };
    let ends = typed.close.is_none_or(|close| line[at..close].trim().is_empty());
    let end = typed.close.filter(|_| ends).map_or(at, |close| close + 1);
    if !ends {
        // More follows in the brackets: only this source is written.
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
    /// What is typed after `[@`, for the shell to look for.
    pub fn cite_query(&self) -> Option<&str> {
        if !self.sel.is_empty() || !self.more.is_empty() || self.vim_commands() {
            return None;
        }
        let line = self.line_range(self.cursor());
        let at = self.cursor() - line.start;
        let typed = typed(&self.content[line.clone()], at)?;
        (!self.in_code(line.start)).then(|| &self.content[line.start + typed.query..self.cursor()])
    }

    /// The sources found for `query`. They are offered only while it is what is typed.
    pub fn set_cited(&mut self, cited: Cited, cx: &mut Context<Self>) {
        self.cited = Some(cited);
        cx.notify();
    }

    /// The sources offered for what is typed; an empty list while they are looked for.
    pub(super) fn sources(&self, c: usize) -> Option<(usize, Vec<Choice<'_>>)> {
        let query = self.cite_query()?;
        let found = self.cited.as_ref().filter(|cited| cited.query == query);
        let sources = found.iter().flat_map(|cited| cited.sources.iter().map(Choice::Source));
        Some((c - query.len(), sources.collect()))
    }

    /// The source chosen in the list is cited, once its page is asked for if the settings say so.
    pub(super) fn choose_source(&mut self, source: Citable, cx: &mut Context<Self>) {
        match self.cited.as_ref() {
            Some(cited) if cited.ask => cx.emit(EditorEvent::Locate(source)),
            Some(cited) => self.cite(&[source.choice(None)], cited.format, true, cx),
            None => {}
        }
    }

    /// Cites these sources at the cursor, as one step to undo: in place of what is typed after `[@`, in the
    /// citation the cursor is in, or as a new one. `typing`: they were chosen for what is typed.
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
            // What is selected gives way.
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
            ("Vu [@qui|", Pandoc, "Vu [@b2, p. 12]|"),
            ("Vu [@qui|] ici", Pandoc, "Vu [@b2, p. 12]| ici"),
            ("Vu [@quiet harb| puis", Pandoc, "Vu [@b2, p. 12]| puis"),
            ("Vu [@qui|]", Wikilink, "Vu [[Refs/b2|b2]], p. 12|"),
            ("Vu [@qui|]", Both, "Vu [@b2, p. 12] [[Refs/b2|b2]]|"),
            ("Vu [@a; @qui|]", Pandoc, "Vu [@a; @b2, p. 12]|"),
            ("Vu [@a, p. 3; @qui|", Pandoc, "Vu [@a, p. 3; @b2, p. 12]|"),
            ("Vu [@a; @qui|]", Both, "Vu [@a; @b2, p. 12] [[Refs/b2|b2]]|"),
            ("Vu [@a; @qui|]", Wikilink, "Vu [@a; @b2, p. 12]|"),
            ("Vu [@qui|; @a]", Pandoc, "Vu [@b2, p. 12|; @a]"),
            ("Vu [@a][@|]", Pandoc, "Vu [@a][@b2, p. 12]|"),
        ] {
            assert_eq!(cite(line, format, true), expected, "{line} {format:?}");
        }
    }

    #[test]
    fn with_nothing_typed_it_is_a_new_one_or_one_more() {
        use CiteFormat::*;
        for (line, format, expected) in [
            ("Vu |ici", Pandoc, "Vu [@b2, p. 12]|ici"),
            ("Vu [@|", Pandoc, "Vu [@b2, p. 12]|"),
            ("Vu [@a|] ici", Pandoc, "Vu [@a; @b2, p. 12]| ici"),
            ("Vu [@a, p. 3|] ici", Both, "Vu [@a, p. 3; @b2, p. 12] [[Refs/b2|b2]]| ici"),
        ] {
            assert_eq!(cite(line, format, false), expected, "{line} {format:?}");
        }
    }
}
