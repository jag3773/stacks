//! The columns of a view: what each id of a base stands for, its title, and its value in a note.

use logic::{
    base::{BaseConfig, Formula, MainFile, note_property, parse_formula},
    front::PropertyValue,
    lang::{date_name, time_name, tr},
};
use store::index::Facts;

/// Where the values of a column come from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A property of the note, by its name.
    Property(String),
    /// The name of the note, or the property that stands for it when it is filled. It opens the note.
    Note(Option<String>),
    /// The main file of a source: a link that opens it, named after its format.
    File(MainFile),
    Path,
    Folder,
    Extension,
    Size,
    Modified,
    Tags,
    /// Not known here: its formula, if it is one.
    Unknown(Option<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// As the base writes it: `status`, `note.status`, `file.name`, `formula.age`.
    pub id: String,
    /// The name the base gives it, or its own.
    pub title: String,
    pub source: Source,
}

impl Column {
    pub(crate) fn new(base: &BaseConfig, id: &str) -> Column {
        let source = Source::of(base, id);
        let named =
            |known: &str| known == id || (note_property(id).is_some() && note_property(known) == note_property(id));
        let given = base.properties.iter().find(|(known, _)| named(known));
        let given = given.and_then(|(_, conf)| conf.display_name.clone()).filter(|name| !name.trim().is_empty());
        let title = given.unwrap_or_else(|| match &source {
            Source::Note(_) if id.starts_with("file.") => tr("Name", "Nom").to_string(),
            Source::Path => tr("Path", "Chemin").to_string(),
            Source::Folder => tr("Folder", "Dossier").to_string(),
            Source::Extension => tr("Extension", "Extension").to_string(),
            Source::Size => tr("Size", "Taille").to_string(),
            Source::Modified => tr("Modified", "Modifiée").to_string(),
            Source::Tags => tr("Tags", "Tags").to_string(),
            _ => note_property(id).unwrap_or(id.strip_prefix("formula.").unwrap_or(id)).to_string(),
        });
        Column { id: id.to_string(), title, source }
    }

    /// The property a cell of this column rewrites.
    pub fn property(&self) -> Option<&str> {
        match &self.source {
            Source::Property(name) => Some(name),
            _ => None,
        }
    }

    /// Its cells are the way to the note.
    pub fn opens(&self) -> bool {
        matches!(self.source, Source::Note(_))
    }
}

impl Source {
    pub(crate) fn of(base: &BaseConfig, id: &str) -> Source {
        let id = id.trim();
        if let Some(name) = id.strip_prefix("formula.") {
            let Some((_, text)) = base.formulas.iter().find(|(known, _)| known == name) else {
                return Source::Unknown(None);
            };
            return match parse_formula(text) {
                Formula::Property(name) => Source::Property(name),
                Formula::NoteLink(shown) => Source::Note(shown),
                Formula::MainFile(file) => Source::File(file),
                Formula::Unsupported(text) => Source::Unknown(Some(text)),
            };
        }
        match id {
            "file.name" | "file.basename" | "file.file" => Source::Note(None),
            "file.path" => Source::Path,
            "file.folder" => Source::Folder,
            "file.ext" => Source::Extension,
            "file.size" => Source::Size,
            "file.mtime" => Source::Modified,
            "file.tags" => Source::Tags,
            _ => note_property(id).map_or(Source::Unknown(None), |name| Source::Property(name.to_string())),
        }
    }

    /// The property it reads.
    pub(crate) fn key(&self) -> Option<&String> {
        match self {
            Source::Property(name) | Source::Note(Some(name)) => Some(name),
            _ => None,
        }
    }

    /// Its value in a note, as a cell shows it. `at`: where the values of its property are in `Facts::values`.
    pub(crate) fn value(&self, note: &Facts, at: Option<usize>) -> PropertyValue {
        let property = || at.and_then(|at| note.values[at].clone()).unwrap_or(PropertyValue::Null);
        match self {
            // `View::rows` puts the file there, once it is found.
            Source::Property(_) | Source::File(_) => property(),
            Source::Note(_) => {
                let shown = property().text();
                if shown.trim().is_empty() { note.path.stem().into() } else { shown.into() }
            }
            Source::Path => note.path.as_str().into(),
            Source::Folder => note.path.parent().as_str().into(),
            Source::Extension => note.path.extension().into(),
            Source::Size => PropertyValue::Number(note.size as f64),
            Source::Modified => {
                let (y, m, d, hour, minute) = platform::clock::local_at(note.mtime_ns.div_euclid(1_000_000_000));
                format!("{} {}", date_name((y, m, d)), time_name((hour, minute))).into()
            }
            Source::Tags => note.tags.clone().into(),
            Source::Unknown(_) => PropertyValue::Null,
        }
    }

    /// Its value in a note, to sort by.
    pub(crate) fn sorted(&self, note: &Facts, at: Option<usize>) -> PropertyValue {
        match self {
            // To the nanosecond, where the cell stops at the minute.
            Source::Modified => PropertyValue::Number(note.mtime_ns as f64),
            _ => self.value(note, at),
        }
    }
}
