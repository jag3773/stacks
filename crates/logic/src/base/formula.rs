//! The formulas a table can show: a property under another name, and the link to the note itself, which is how the
//! library's own base makes titles that open. Any other is kept with its text, and never guessed.

use super::{
    expr::property,
    lex::{Kind, tokens},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Formula {
    /// The value of a property of the note.
    Property(String),
    /// A link to the note, `file.asLink(…)`, that shows this property; its name without one, or when it is empty.
    NoteLink(Option<String>),
    /// A formula this program does not know, as written.
    Unsupported(String),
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
    known.unwrap_or_else(|| Formula::Unsupported(text.trim().to_string()))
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
}
