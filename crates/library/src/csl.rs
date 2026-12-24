//! Citations and bibliographies in a CSL style, through citeproc-js: the processor the plugin uses, so both
//! write the same text for the same note.
//!
//! citeproc-js is Frank Bennett's, unmodified, under the CPAL; the style and the locale that come with the app
//! are the Citation Style Language project's, under CC BY-SA 3.0. See NOTICE.md.

#[cfg(feature = "citeproc")]
mod engine;
mod info;
mod locator;
#[cfg(feature = "citeproc")]
mod processor;
#[cfg(feature = "citeproc")]
mod tree;

use std::fmt;

use logic::lang::tr;
use serde::Deserialize;

pub use info::{StyleInfo, locale_lang, style_info};
pub use locator::{LocatorLabel, split_locator};
#[cfg(feature = "citeproc")]
pub use processor::CslProcessor;

use crate::citation::{CslItem, field_labels, missing_fields};

/// The Chicago author-date style and the US English locale, as CSL XML.
pub const BUNDLED_STYLE: &str = include_str!("csl/chicago-author-date.csl");
pub const BUNDLED_LOCALE: &str = include_str!("csl/locales-en-US.xml");
pub const BUNDLED_STYLE_TITLE: &str = "Chicago Manual of Style (author-date)";

/// A citation or a bibliography, ready to paste in a word processor, a plain editor or a note.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Formatted {
    pub html: String,
    pub text: String,
    pub markdown: String,
}

/// One source of a citation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cite {
    pub id: String,
    /// "p. 12", "chap. 3"; a bare "45" is a page.
    pub locator: Option<String>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    /// "(1989)": the sentence already names the author.
    pub suppress_author: bool,
}

impl Cite {
    pub fn new(id: &str) -> Cite {
        Cite { id: id.to_string(), ..Cite::default() }
    }
}

/// Why a style cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CslError {
    NotAStyle(String),
    NotALocale(String),
    /// The style only points to another one, whose address this is.
    Dependent(String),
    NoBibliography,
    /// The processor stopped on these records.
    Engine(String),
}

impl fmt::Display for CslError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let with = |f: &mut fmt::Formatter<'_>, what: &str, why: &str| match why {
            "" => write!(f, "{what}."),
            why => write!(f, "{what}{} {why}.", tr(":", " :")),
        };
        match self {
            CslError::NotAStyle(why) => with(f, tr("This isn't a CSL style", "Ce n'est pas un style CSL"), why),
            CslError::NotALocale(why) => {
                with(f, tr("This isn't a CSL locale", "Ce n'est pas un fichier de langue CSL"), why)
            }
            CslError::Dependent(parent) => with(
                f,
                tr(
                    "This CSL style only points to another. Use that one instead",
                    "Ce style CSL ne fait que renvoyer à un autre. Utilisez cet autre style",
                ),
                parent,
            ),
            CslError::NoBibliography => {
                f.write_str(tr("This style has no bibliography.", "Ce style n'a pas de bibliographie."))
            }
            CslError::Engine(why) => {
                with(f, tr("These sources can't be formatted", "Ces sources ne peuvent pas être mises en forme"), why)
            }
        }
    }
}

impl std::error::Error for CslError {}

/// Why a file is not a locale.
#[cfg(feature = "citeproc")]
fn no_lang() -> String {
    tr("it has no xml:lang", "il n'a pas de xml:lang").to_string()
}

/// The records that lack fields their type needs, as "key: issued, publisher".
pub fn incomplete(items: &[CslItem]) -> Vec<String> {
    let lacks = |item: &CslItem| {
        let missing = missing_fields(item);
        (!missing.is_empty()).then(|| format!("{}: {}", item.id, field_labels(&missing)))
    };
    items.iter().filter_map(lacks).collect()
}
