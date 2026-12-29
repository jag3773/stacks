//! How the links of a vault are written.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// The name alone when no other file has it, the whole path otherwise.
    Shortest,
    /// From the folder of the note.
    Relative,
    /// From the top of the vault.
    Absolute,
}

/// How new links are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Links {
    /// `[text](path)` rather than `[[path]]`, if the vault says it.
    pub markdown: Option<bool>,
    pub form: Option<Form>,
}

impl Links {
    /// The vault says how links are written.
    pub fn said(&self) -> bool {
        self.markdown == Some(true) || self.form.is_some()
    }

    /// The link to the file `to` written in a note of the folder `folder`, both from the top of the vault. `alone`: no
    /// other file has its name. `text`: what is read instead of the name. `shown`: a picture or an embed.
    /// `markdown`: what to do if the vault does not say.
    pub fn write(
        &self,
        to: &str,
        folder: &str,
        alone: bool,
        text: Option<&str>,
        shown: bool,
        markdown: bool,
    ) -> String {
        let name = to.rsplit('/').next().unwrap_or(to);
        let path = match self.form.unwrap_or(Form::Shortest) {
            Form::Shortest if alone => name.to_string(),
            Form::Relative => way(folder, to),
            _ => to.to_string(),
        };
        let mark = if shown { "!" } else { "" };
        let bare = |path: &str| path.strip_suffix(".md").unwrap_or(path).to_string();
        if self.markdown.unwrap_or(markdown && self.form.is_none()) {
            let text = text.map(str::to_string).unwrap_or_else(|| if shown { String::new() } else { bare(name) });
            return format!("{mark}[{text}]({})", encoded(&path));
        }
        let (path, name) = (bare(&path), bare(name));
        // A path is long to read: the name shows in its place.
        let text = text.map(str::to_string).or_else(|| (path != name && !shown).then(|| name.clone()));
        match text.filter(|text| *text != path) {
            Some(text) => format!("{mark}[[{path}|{text}]]"),
            None => format!("{mark}[[{path}]]"),
        }
    }
}

/// The way from a folder to a file.
fn way(folder: &str, to: &str) -> String {
    let folder: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let to: Vec<&str> = to.split('/').collect();
    let same = folder.iter().zip(&to[..to.len() - 1]).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; folder.len() - same];
    parts.extend(&to[same..]);
    parts.join("/")
}

/// A path in the brackets of a Markdown link: what would end it is written `%20`, `%28`…
pub fn encoded(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        match c {
            ' ' | '(' | ')' | '<' | '>' | '%' | '#' | '?' => out.push_str(&format!("%{:02X}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_written_as_the_vault_writes_them() {
        let wiki = |form| Links { markdown: Some(false), form };
        let (to, from) = ("Refs/Old note.md", "Notes/x");
        assert_eq!(wiki(None).write(to, from, true, None, false, false), "[[Old note]]");
        assert_eq!(wiki(None).write(to, from, false, None, false, false), "[[Refs/Old note|Old note]]");
        assert_eq!(
            wiki(Some(Form::Relative)).write(to, from, true, None, false, false),
            "[[../../Refs/Old note|Old note]]"
        );
        assert_eq!(wiki(Some(Form::Absolute)).write("a.png", from, true, None, true, false), "![[a.png]]");
        assert_eq!(wiki(Some(Form::Absolute)).write("f/a.png", from, true, None, true, false), "![[f/a.png]]");
        let markdown = |form| Links { markdown: Some(true), form };
        assert_eq!(markdown(None).write(to, from, true, None, false, false), "[Old note](Old%20note.md)");
        assert_eq!(
            markdown(Some(Form::Relative)).write(to, "Refs", true, Some("x"), false, false),
            "[x](Old%20note.md)"
        );
        assert_eq!(
            markdown(Some(Form::Absolute)).write("f/a (1).png", from, true, None, true, false),
            "![](f/a%20%281%29.png)"
        );
    }
}
