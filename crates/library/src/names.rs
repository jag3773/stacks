//! Personal and organization names as citation records need them.
//!
//! Notes keep names readable: `authors: ["[[Jane Doe]]"]`. Most names split correctly by rule ("Jane
//! Doe", "Ludwig van Beethoven", "Martin Luther King Jr."). When a name does not (a family name of two
//! words, an organization), the property carries its sort form as well:
//!
//! - `"[[Gabriel García Márquez|García Márquez, Gabriel]]"`: a link, with the split as its alias;
//! - `"García Márquez, Gabriel"`: plain text;
//! - `"{Mission Network News}"`: in braces, a name used as it is.
//!
//! These are BibTeX's conventions, so names survive an export unchanged.

use logic::front::PropertyValue;

use crate::{
    js::{collapse_space, re, trim},
    text::as_text,
};

/// A name in its parts. A part that is absent is `None`, never an empty text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonName {
    pub given: Option<String>,
    pub family: Option<String>,
    /// A name never split, such as an organization's.
    pub literal: Option<String>,
    /// "van", "de la": part of the family name for the styles that keep it when sorting.
    pub particle: Option<String>,
    /// "Jr.", "III".
    pub suffix: Option<String>,
}

impl PersonName {
    pub fn literal(name: &str) -> PersonName {
        PersonName { literal: filled(name), ..PersonName::default() }
    }

    fn is_empty(&self) -> bool {
        self.literal.is_none() && self.family.is_none() && self.given.is_none()
    }
}

const PARTICLES: &[&str] = &[
    "da", "das", "de", "del", "della", "der", "di", "dos", "du", "la", "le", "ten", "ter", "van", "von", "zu", "den",
    "op", "'t", "al", "el", "bin", "ibn",
];

fn is_particle(word: &str) -> bool {
    PARTICLES.contains(&word.to_lowercase().as_str())
}

fn is_suffix(word: &str) -> bool {
    re!(r"(?i)^(jr\.?|sr\.?|ii|iii|iv|v|phd|ph\.d\.|md|m\.d\.)$").is_match(word)
}

/// The name holds a word that marks an organization.
fn is_organization(name: &str) -> bool {
    re!(concat!(
        r"(?i)\b(inc|llc|ltd|corp|company|corporation|university|college|institute|institution|press|association",
        r"|foundation|ministries|ministry|church|society|council|committee|agency|department|organization",
        r"|organisation|group|team|network|news|media|publishing|publishers|books|labs?|project|center|centre",
        r"|alliance|partners|international|global|services|board|office|government|bureau|commission|consortium",
        r"|federation|union|school|academy|museum|library|wiki|wikipedia|staff|editors|contributors)\b"
    ))
    .is_match(name)
}

fn filled(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

/// The parts that are there, on one line.
fn joined(parts: &[&Option<String>]) -> String {
    collapse_space(&parts.iter().filter_map(|p| p.as_deref()).collect::<Vec<_>>().join(" "))
}

/// In display order: "Gabriel García Márquez", "Ludwig van Beethoven", "Martin Luther King Jr.".
pub fn display_name(n: &PersonName) -> String {
    match &n.literal {
        Some(literal) => literal.clone(),
        None => joined(&[&n.given, &n.particle, &n.family, &n.suffix]),
    }
}

/// In sort order, as BibTeX writes it: "García Márquez, Gabriel", "King, Jr., Martin Luther", "{WHO}".
pub fn sort_form(n: &PersonName) -> String {
    if let Some(literal) = &n.literal {
        return format!("{{{literal}}}");
    }
    let family = joined(&[&n.particle, &n.family]);
    [Some(&family), n.suffix.as_ref(), n.given.as_ref()]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Splits a name written in display order ("Jane Doe"), sort order ("Doe, Jane") or braces ("{Org}").
/// A single word, or a name with an organization's word in it, is used as it is.
pub fn parse_name(raw: &str) -> PersonName {
    let s = collapse_space(raw);
    if let Some(inner) = s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|inner| !inner.is_empty()) {
        return PersonName::literal(&collapse_space(inner));
    }
    let mut parts: Vec<String> = s.split(',').map(collapse_space).filter(|p| !p.is_empty()).collect();
    if s.contains(',') && parts.len() >= 2 {
        return from_sort_order(&mut parts);
    }
    let mut words: Vec<&str> = s.split(' ').collect();
    if words.len() == 1 || is_organization(&s) {
        return PersonName::literal(&s);
    }
    let last = words[words.len() - 1];
    let suffix = (words.len() > 2 && is_suffix(last.strip_suffix(',').unwrap_or(last))).then(|| {
        words.pop();
        last.to_string()
    });
    // The family name is the last word, with the particles right before it.
    let family = words.len() - 1;
    let mut start = family;
    while start > 1 && is_particle(words[start - 1]) {
        start -= 1;
    }
    let given = words[..start].join(" ");
    PersonName {
        given: filled(given.strip_suffix(',').unwrap_or(&given)),
        particle: filled(&words[start..family].join(" ")),
        family: filled(words[family]),
        suffix,
        literal: None,
    }
}

/// "King, Jr., Martin Luther" or "King, Martin Luther, Jr.", split at its commas.
fn from_sort_order(parts: &mut Vec<String>) -> PersonName {
    let suffix = if parts.len() >= 3 && is_suffix(&parts[1]) {
        Some(parts.remove(1))
    } else if parts.len() >= 3 && is_suffix(&parts[parts.len() - 1]) {
        parts.pop()
    } else {
        None
    };
    let words: Vec<&str> = parts[0].split(' ').collect();
    let particles = words[..words.len() - 1].iter().take_while(|w| is_particle(w)).count();
    PersonName {
        family: filled(&words[particles..].join(" ")),
        particle: filled(&words[..particles].join(" ")),
        given: filled(&parts[1..].join(", ")),
        suffix,
        literal: None,
    }
}

/// The property value of a person: a link or plain text, with the sort form only when the display form
/// would not split the same way.
pub fn name_value(n: &PersonName, as_link: bool) -> String {
    let display = display_name(n);
    let exact = parse_name(&display) == *n;
    if !as_link {
        return if exact { display } else { sort_form(n) };
    }
    // These characters would break the link, or send it elsewhere.
    let target = collapse_space(&display.replace(['[', ']', '|', '#', '^', '\\', '/', ':'], " "));
    match (target.is_empty(), exact) {
        (true, _) => String::new(),
        (_, true) => format!("[[{target}]]"),
        _ => format!("[[{target}|{}]]", sort_form(n)),
    }
}

/// A name from a property value: "[[Target|Sort, Form]]", "[[Target]]", "Doe, Jane" or "{Org}".
pub fn name_from_value(v: &str) -> PersonName {
    let s = trim(v);
    let Some(link) = re!(r"^\[\[([^\]|#]+)(?:#[^\]|]*)?(?:\|([^\]]*))?\]\]$").captures(s) else {
        return parse_name(s);
    };
    // An alias in sort form (a comma, or braces) says how to split; any other is only display text.
    let alias = link.get(2).map(|a| trim(a.as_str())).unwrap_or_default();
    parse_name(if alias.contains(',') || re!(r"^\{.+\}$").is_match(alias) { alias } else { &link[1] })
}

/// The names of a property, whether it holds one or a list.
pub fn names_from_property(v: &PropertyValue) -> Vec<PersonName> {
    let items = match v {
        PropertyValue::List(items) => items.clone(),
        other => vec![as_text(other)],
    };
    items.iter().map(|item| name_from_value(item)).filter(|n| !n.is_empty()).collect()
}

/// The family name a citekey uses: the family without its particle, or the whole literal.
pub fn family_of(n: &PersonName) -> String {
    n.literal.as_ref().or(n.family.as_ref()).or(n.given.as_ref()).cloned().unwrap_or_default()
}
