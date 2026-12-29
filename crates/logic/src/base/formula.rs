//! The formulas a table can show: a property under another name, and the link to the note itself, which is how the
//! library's own base makes titles that open, and the file of a source, as that base writes it. Any other is kept with its text, and never guessed.

use super::{
    expr::property,
    lex::{Kind, tokens},
    starter::main_file_formula,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Formula {
    /// The value of a property of the note.
    Property(String),
    /// A link to the note, `file.asLink(…)`, that shows this property; its name without one, or when it is empty.
    NoteLink(Option<String>),
    /// The main file of a source, as `starter_base` writes it.
    MainFile(MainFile),
    /// A formula this program does not know, as written.
    Unsupported(String),
}

/// For each format in turn, the first such file that these properties name, in their order; else the first there is.
#[derive(Clone, Debug, PartialEq)]
pub struct MainFile {
    pub properties: Vec<String>,
    pub formats: Vec<String>,
}

impl MainFile {
    /// The formula is long, and always made by `main_file_formula`: it is this one if the names found in it make the
    /// same text again.
    fn parse(text: &str) -> Option<MainFile> {
        let after = |mark: &str| {
            let mut names: Vec<String> = Vec::new();
            for (at, _) in text.match_indices(mark) {
                let mut read = serde_json::Deserializer::from_str(&text[at + mark.len()..]).into_iter::<String>();
                let name = read.next()?.ok()?;
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            Some(names)
        };
        let file = MainFile { properties: after("note[")?, formats: after(".ext.lower() == ")? };
        let sources: Vec<&str> = file.properties.iter().map(String::as_str).collect();
        (!sources.is_empty() && main_file_formula(&sources, &file.formats) == text.trim()).then_some(file)
    }

    /// `find` gives the file that a link reaches, if there is one.
    pub fn choose<T>(
        &self,
        links: &[String],
        find: impl Fn(&str) -> Option<T>,
        format: impl Fn(&T) -> String,
    ) -> Option<T> {
        let mut files: Vec<(String, T)> =
            links.iter().filter_map(|link| find(link)).map(|file| (format(&file).to_lowercase(), file)).collect();
        let wanted =
            self.formats.iter().find_map(|format| files.iter().position(|(is, _)| *is == format.to_lowercase()));
        (!files.is_empty()).then(|| files.swap_remove(wanted.unwrap_or(0)).1)
    }
}

pub fn parse_formula(text: &str) -> Formula {
    let tokens = tokens(text);
    let word = |kind: &Kind, name: &str| matches!(kind, Kind::Word(w) if w == name);
    let known = match tokens.kinds.as_slice() {
        _ if !tokens.whole => None,
        [file, Kind::Dot, link, Kind::Open('('), shown @ .., Kind::Close(')')]
            if word(file, "file") && word(link, "asLink") =>
        {
            match shown {
                [] => Some(Formula::NoteLink(None)),
                shown => property(shown).map(|name| Formula::NoteLink(Some(name))),
            }
        }
        kinds => property(kinds).map(Formula::Property),
    };
    known
        .or_else(|| MainFile::parse(text).map(Formula::MainFile))
        .unwrap_or_else(|| Formula::Unsupported(text.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_shows_a_property_or_the_link_to_the_note() {
        let link = |name: &str| Formula::NoteLink(Some(name.into()));
        for (text, read) in [
            ("file.asLink(note[\"title\"])", link("title")),
            ("file.asLink(note.title)", link("title")),
            (" file.asLink( title ) ", link("title")),
            ("file.asLink()", Formula::NoteLink(None)),
            ("note[\"Reading status\"]", Formula::Property("Reading status".into())),
            ("year", Formula::Property("year".into())),
        ] {
            assert_eq!(parse_formula(text), read, "{text}");
        }
        for text in
            ["file.asLink(\"x\" + title)", "price * 2", "file.asLink(title", "", "file.asLink(title).a()", "\"é"]
        {
            assert_eq!(parse_formula(text), Formula::Unsupported(text.into()), "{text}");
        }
    }

    #[test]
    fn the_file_of_a_source_is_known_as_the_library_writes_it_and_not_otherwise() {
        let formats = ["pdf".to_string(), "epub".to_string()];
        for (properties, formats) in [(vec!["pdf", "attachments"], &formats[..]), (vec!["a \"b\""], &[])] {
            let text = main_file_formula(&properties, formats);
            let properties = properties.into_iter().map(String::from).collect();
            let file = MainFile { properties, formats: formats.to_vec() };
            assert_eq!(parse_formula(&text), Formula::MainFile(file));
            let other = text.replace("[0]", "[1]");
            assert_eq!(parse_formula(&other), Formula::Unsupported(other.clone()));
        }
    }

    #[test]
    fn the_best_format_comes_before_the_first_file() {
        let file = MainFile { properties: vec![], formats: vec!["pdf".into(), "epub".into()] };
        let find = |link: &str| (!link.starts_with("gone")).then(|| link.to_string());
        let format = |file: &String| file.rsplit('.').next().unwrap_or_default().to_string();
        let chosen = |links: &[&str]| {
            file.choose(&links.iter().map(|link| link.to_string()).collect::<Vec<_>>(), find, format)
                .unwrap_or_default()
        };
        assert_eq!(chosen(&["a.docx", "b.epub", "gone.pdf", "c.PDF", "d.pdf"]), "c.PDF");
        assert_eq!(chosen(&["a.docx", "b.epub"]), "b.epub");
        assert_eq!(chosen(&["a.docx", "b.txt"]), "a.docx");
        assert_eq!(chosen(&["gone.pdf"]), "");
    }
}
