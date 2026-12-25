//! What a vault says of itself in `.obsidian`: where its notes, daily notes and attachments go, how its links are
//! written, what its searches leave out. Read, never written (`platform::obsidian` reads the files).

mod links;

pub use links::{Form, Links, encoded};

use regex::Regex;
use serde_json::Value;

use crate::{dates::Date, moment};

/// A folder of the vault, as `/`-separated names from its top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// Nothing is said: the app does as it always did.
    #[default]
    Unsaid,
    /// The top of the vault, for an empty one, or this folder.
    Folder(String),
    /// The folder of the note, or this folder in it.
    Beside(String),
}

impl Place {
    /// The folder, for a note that is in `beside`.
    pub fn of(&self, beside: &str) -> Option<String> {
        match self {
            Place::Unsaid => None,
            Place::Folder(folder) => Some(folder.clone()),
            Place::Beside(under) => {
                Some([beside, under].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/"))
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Daily {
    pub folder: Option<String>,
    /// May have folders in it: `YYYY/MM/YYYY-MM-DD`.
    pub format: Option<String>,
    /// The path of the template, with or without `.md`.
    pub template: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Habits {
    pub attachments: Place,
    pub new_notes: Place,
    pub daily: Daily,
    pub links: Links,
    /// The folder of the templates.
    pub templates: Option<String>,
    excluded: Vec<Excluded>,
}

#[derive(Clone, Debug)]
enum Excluded {
    /// What starts so, whatever the case.
    Path(String),
    Pattern(Regex),
}

/// Without the slashes around it and without `.` or `..`, which nothing here may use to leave the vault.
fn tidy(path: &str) -> String {
    let parts = path.split(['/', '\\']).map(str::trim).filter(|part| !matches!(*part, "" | "." | ".."));
    parts.collect::<Vec<_>>().join("/")
}

impl Habits {
    /// From the texts of `app.json`, `daily-notes.json` and `templates.json`. What cannot be read says nothing.
    pub fn read(app: &str, daily: &str, templates: &str) -> Habits {
        let parse = |text: &str| serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        let (app, daily, templates) = (parse(app), parse(daily), parse(templates));
        let text = |of: &Value, key: &str| of.get(key).and_then(Value::as_str).map(str::trim).map(str::to_string);
        let some = |of: &Value, key: &str| text(of, key).map(|path| tidy(&path)).filter(|path| !path.is_empty());
        let place = |path: String| match path.strip_prefix("./") {
            Some(under) => Place::Beside(tidy(under)),
            None if path == "." => Place::Beside(String::new()),
            None => Place::Folder(tidy(&path)),
        };
        let new_notes = match text(&app, "newFileLocation").as_deref() {
            Some("root") => Place::Folder(String::new()),
            Some("current") => Place::Beside(String::new()),
            Some("folder") => some(&app, "newFileFolderPath").map_or(Place::Unsaid, Place::Folder),
            _ => Place::Unsaid,
        };
        let filters = app.get("userIgnoreFilters").and_then(Value::as_array).into_iter().flatten();
        let filter = |written: &str| match written.strip_prefix('/').and_then(|rest| rest.strip_suffix('/')) {
            Some(pattern) if !pattern.is_empty() => Regex::new(pattern).ok().map(Excluded::Pattern),
            _ => Some(written.trim_start_matches('/').to_lowercase()).filter(|p| !p.is_empty()).map(Excluded::Path),
        };
        Habits {
            attachments: text(&app, "attachmentFolderPath").filter(|p| !p.is_empty()).map_or(Place::Unsaid, place),
            new_notes,
            templates: some(&templates, "folder"),
            daily: Daily {
                folder: some(&daily, "folder"),
                format: text(&daily, "format").filter(|format| !format.is_empty()),
                template: some(&daily, "template"),
            },
            links: Links {
                markdown: app.get("useMarkdownLinks").and_then(Value::as_bool),
                form: match text(&app, "newLinkFormat").as_deref() {
                    Some("shortest") => Some(Form::Shortest),
                    Some("relative") => Some(Form::Relative),
                    Some("absolute") => Some(Form::Absolute),
                    _ => None,
                },
            },
            excluded: filters.filter_map(Value::as_str).filter_map(filter).collect(),
        }
    }

    pub fn excludes_some(&self) -> bool {
        !self.excluded.is_empty()
    }

    /// Searches, the graph and the notes brought back leave this file out.
    pub fn excludes(&self, path: &str) -> bool {
        !self.excluded.is_empty() && {
            let folded = path.to_lowercase();
            self.excluded.iter().any(|out| match out {
                Excluded::Path(start) => folded.starts_with(start),
                Excluded::Pattern(pattern) => pattern.is_match(path),
            })
        }
    }
}

impl Daily {
    /// The path of the note of a day, without `.md`.
    pub fn path(&self, date: Date) -> String {
        let name = tidy(&moment::format(self.format.as_deref().unwrap_or("YYYY-MM-DD"), date, (0, 0)));
        // A format that says nothing of the day would give every day the same note.
        let name = if name.is_empty() { crate::lang::date_name(date) } else { name };
        match &self.folder {
            Some(folder) => format!("{folder}/{name}"),
            None => name,
        }
    }

    pub fn name(&self, date: Date) -> String {
        self.path(date).rsplit('/').next().unwrap_or_default().to_string()
    }

    /// Its name does not tell the day alone: the folders that the format makes count.
    pub fn by_path(&self) -> bool {
        self.format.as_ref().is_some_and(|format| format.contains('/'))
    }

    /// What a link to the day is written with.
    pub fn link(&self, date: Date) -> String {
        if self.by_path() { self.path(date) } else { self.name(date) }
    }

    /// The day around `today` whose note `link` names.
    pub fn day_named(&self, link: &str, today: Date) -> Option<Date> {
        let now = crate::dates::day_number(today);
        let near = (0..=400).flat_map(|n| [now + n, now - n]).map(crate::dates::day_of);
        near.into_iter().find(|&date| link == self.link(date) || link == self.path(date))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = r##"{"attachmentFolderPath": "./files", "newFileLocation": "folder", "newFileFolderPath": "/Inbox/",
        "userIgnoreFilters": ["Archive/", "/\\.draft\\.md$/", "/(/", 3], "useMarkdownLinks": true,
        "newLinkFormat": "relative", "vimMode": true}"##;

    #[test]
    fn the_settings_are_read() {
        let habits = Habits::read(
            APP,
            r#"{"folder": "Journal", "format": "YYYY/MM/DD", "template": "Templates/Day.md"}"#,
            r#"{"folder": "Refs/Models/"}"#,
        );
        assert_eq!(habits.attachments, Place::Beside("files".into()));
        assert_eq!(habits.new_notes, Place::Folder("Inbox".into()));
        assert_eq!(habits.links, Links { markdown: Some(true), form: Some(Form::Relative) });
        assert_eq!(habits.daily.path((2026, 1, 4)), "Journal/2026/01/04");
        assert_eq!(
            (habits.daily.name((2026, 1, 4)), habits.daily.link((2026, 1, 4))),
            ("04".into(), "Journal/2026/01/04".into())
        );
        assert_eq!(habits.templates.as_deref(), Some("Refs/Models"));
        assert_eq!(habits.daily.template.as_deref(), Some("Templates/Day.md"));
        assert!(habits.excludes("archive/a.md") && habits.excludes("x/a.draft.md"));
        assert!(!habits.excludes("Archived.md") && !habits.excludes("x/a.md"));
        assert_eq!(habits.attachments.of("a/b"), Some("a/b/files".into()));
        assert_eq!(habits.attachments.of(""), Some("files".into()));
    }

    #[test]
    fn what_is_not_said_or_cannot_be_read_says_nothing() {
        for (app, daily) in [("", ""), ("{", "[]"), (r#"{"attachmentFolderPath": 3, "newFileLocation": "x"}"#, "3")] {
            let habits = Habits::read(app, daily, "");
            assert_eq!((habits.attachments, habits.new_notes), (Place::Unsaid, Place::Unsaid), "{app}");
            assert_eq!(habits.daily, Daily::default());
            assert_eq!(habits.links, Links::default());
        }
        assert_eq!(Daily::default().path((2026, 1, 4)), "2026-01-04");
        let habits = Habits::read(r#"{"attachmentFolderPath": "/", "newFileLocation": "current"}"#, "", "");
        assert_eq!((habits.attachments.of("a"), habits.new_notes.of("a")), (Some("".into()), Some("a".into())));
    }

    #[test]
    fn no_setting_leads_out_of_the_vault() {
        let habits = Habits::read(
            r#"{"attachmentFolderPath": "../../etc"}"#,
            r#"{"folder": "../x", "format": "[../..]/DD"}"#,
            "",
        );
        assert_eq!(habits.attachments, Place::Folder("etc".into()));
        assert_eq!(habits.daily.path((2026, 1, 4)), "x/04");
        assert_eq!(Habits::read("", r#"{"format": "[..]"}"#, "").daily.path((2026, 1, 4)), "2026-01-04");
    }

    #[test]
    fn a_link_names_its_day() {
        let daily = Daily { folder: Some("J".into()), format: Some("DD.MM.YYYY".into()), template: None };
        let today = (2026, 1, 4);
        assert_eq!(daily.day_named("05.01.2026", today), Some((2026, 1, 5)));
        assert_eq!(daily.day_named("J/03.01.2026", today), Some((2026, 1, 3)));
        assert_eq!(daily.day_named("Plan", today), None);
    }
}
