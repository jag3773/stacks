//! What the first page of a PDF says of itself, when it names no DOI or ISBN to look up: the byline of
//! its title block and, for a web page printed from a browser, the page's address and the day.

use crate::{
    js::{collapse_space, re, trim},
    metadata::dates::parse_date,
    pdf::{Opening, TextItem},
};

/// A line of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfLine {
    pub text: String,
    /// The size of its largest font.
    pub size: f64,
    /// How high its foot is on the page.
    pub y: f64,
}

/// What a PDF's opening pages and properties give, for the inbox.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfInfo {
    /// The text of the pages read, to look for an identifier in.
    pub text: String,
    pub title: Option<String>,
    pub author: Option<String>,
    /// The lines of the first page.
    pub lines: Vec<PdfLine>,
    pub creator: Option<String>,
    pub created: Option<String>,
}

impl From<Opening> for PdfInfo {
    fn from(opening: Opening) -> PdfInfo {
        let page = |items: &Vec<TextItem>| items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>().join(" ");
        let filled = |s: Option<String>| s.map(|s| trim(&s).to_string()).filter(|s| !s.is_empty());
        PdfInfo {
            text: opening.pages.iter().map(page).collect::<Vec<_>>().join("\n"),
            lines: opening.pages.first().map(|items| page_lines(items)).unwrap_or_default(),
            title: filled(opening.title),
            author: filled(opening.author),
            creator: filled(opening.creator),
            created: filled(opening.created),
        }
    }
}

/// The items of a page as lines. A line without text is left out.
pub fn page_lines(items: &[TextItem]) -> Vec<PdfLine> {
    let mut lines = Vec::new();
    let mut line = PdfLine::default();
    for (i, item) in items.iter().enumerate() {
        if !trim(&item.text).is_empty() {
            let [a, b, _, d, _, y] = item.transform;
            if trim(&line.text).is_empty() {
                line.y = y;
            }
            line.size = line.size.max(if d == 0. { a.hypot(b) } else { d.abs() });
        }
        line.text.push_str(&item.text);
        if item.ends_line || i + 1 == items.len() {
            let done = std::mem::take(&mut line);
            let text = collapse_space(&done.text);
            if !text.is_empty() {
                lines.push(PdfLine { text, ..done });
            }
        }
    }
    lines
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdfFront {
    pub authors: Vec<String>,
    /// Publication date, ISO.
    pub date: Option<String>,
    /// The web page a browser printed.
    pub url: Option<String>,
    /// The day it was printed, ISO.
    pub accessed: Option<String>,
}

/// Reads the lines of a first page. `creator` and `created` are the document's own properties: the
/// application that made it, and when.
pub fn read_front(lines: &[PdfLine], creator: Option<&str>, created: Option<&str>) -> PdfFront {
    let mut out = PdfFront::default();
    // Every browser writes its user agent as the creator.
    if creator.is_some_and(|c| re!(r"Mozilla/5\.0|\b(?:Chrome|Firefox|Safari|Edg)/\d").is_match(c)) {
        out.url = lines.iter().find_map(|l| footer_url(trim(&l.text)));
        out.accessed = created.and_then(pdf_day);
    }
    let block = title_block(lines);
    // The first line is the title. After it: a line that is only a date, and the names on the line next
    // to it, or on a line that starts with "By".
    let dated = block.iter().enumerate().skip(1).find_map(|(i, line)| Some((i, date_line(line)?)));
    let date_at = dated.map(|(i, _)| i);
    out.date = dated.and_then(|(_, date)| parse_date(date));
    let names = block.iter().enumerate().skip(1).filter(|(i, _)| Some(*i) != date_at).find_map(|(i, line)| {
        let beside_date = date_at.is_some_and(|at| at.abs_diff(i) == 1);
        byline_names(line, !beside_date)
    });
    out.authors = names.unwrap_or_default();
    out
}

/// The address a browser prints at the foot of a page, with or without the count of pages after it.
fn footer_url(line: &str) -> Option<String> {
    let footer = re!(r"(?i)^(https?://\S+)(?:\s+(?:\d+\s*/\s*\d+|Page \d+ of \d+))?$");
    Some(footer.captures(line)?[1].to_string())
}

/// `D:20261120190433+00'00'` as `2026-11-20`.
fn pdf_day(raw: &str) -> Option<String> {
    let m = re!(r"^(?:D:)?(\d{4})(\d{2})(\d{2})").captures(raw)?;
    Some(format!("{}-{}-{}", &m[1], &m[2], &m[3]))
}

/// The date of a line that holds nothing else: "Feb 9, 2026", "Published: 9 February 2026",
/// "March 2024", "2026-02-09".
fn date_line(line: &str) -> Option<&str> {
    let date = re!(concat!(
        r"(?i)^(?:(?:published|updated|posted|last updated)\s*:?\s+)?((?:[A-Za-z]{3,9}\.? \d{1,2}, \d{4})",
        r"|(?:\d{1,2} [A-Za-z]{3,9}\.? \d{4})|(?:[A-Za-z]{3,9} \d{4})|(?:\d{4}-\d{2}-\d{2}))$"
    ));
    Some(date.captures(line)?.get(1)?.as_str())
}

/// To the nearest half point.
fn rounded(size: f64) -> f64 {
    (size * 2. + 0.5).floor() / 2.
}

/// The lines set larger than the body, from the top of the page to the first line of the body. Smaller
/// ones, such as a browser's header, are skipped.
fn title_block(lines: &[PdfLine]) -> Vec<&str> {
    let Some(body) = body_size(lines) else { return Vec::new() };
    let above = lines.iter().take_while(|l| rounded(l.size) != body).filter(|l| rounded(l.size) > body);
    above.map(|l| trim(&l.text)).filter(|text| !text.is_empty()).collect()
}

/// The size most of the page's text is set in; the first one, when two have as much.
fn body_size(lines: &[PdfLine]) -> Option<f64> {
    let mut sizes: Vec<(f64, usize)> = Vec::new();
    for line in lines.iter().filter(|l| l.size > 0.) {
        let (size, length) = (rounded(line.size), line.text.encode_utf16().count());
        match sizes.iter_mut().find(|(known, _)| *known == size) {
            Some((_, total)) => *total += length,
            None => sizes.push((size, length)),
        }
    }
    let most = sizes.iter().map(|(_, total)| *total).max()?;
    sizes.into_iter().find(|(_, total)| *total == most).map(|(size, _)| size)
}

/// The small words inside a name: Teryl van der Berg, Ana de la Cruz.
const PARTICLES: &[&str] =
    &["van", "von", "der", "den", "de", "da", "del", "della", "di", "du", "la", "le", "bin", "al", "ten", "ter"];

/// Words that make a line with capitals the label of a document, or an organization, not a person.
const NOT_A_PERSON: &str = "paper report draft version edition chapter volume part section introduction summary \
    abstract contents appendix figure table study review guide handbook manual brief overview update film press \
    university institute center centre foundation ministry ministries church society association council committee \
    department office group team project inc ltd llc company corporation agency board network alliance translators \
    publishers partners questionnaire questions interview worksheet template form policy plan proposal agenda \
    minutes notes memo letter statement standards framework strategy";

/// The names of a byline ("By A, B and C", "A & B"), if every part of it reads like one.
fn byline_names(line: &str, needs_by: bool) -> Option<Vec<String>> {
    let by = re!(r"(?i)^by\s+").find(line);
    if needs_by && by.is_none() {
        return None;
    }
    let names = &line[by.map_or(0, |by| by.end())..];
    let names: Vec<&str> =
        re!(r"(?i)\s*,\s*(?:and\s+)?|\s+and\s+|\s*&\s*").split(names).map(trim).filter(|n| !n.is_empty()).collect();
    let all_people = (1..=8).contains(&names.len()) && names.iter().all(|name| is_person(name));
    all_people.then(|| names.into_iter().map(str::to_string).collect())
}

fn is_person(name: &str) -> bool {
    let words: Vec<&str> = re!(r"\s+").split(name).collect();
    let last = words.len() - 1;
    let label = |w: &str| {
        let w = w.to_lowercase();
        NOT_A_PERSON.split(' ').any(|label| label == w.strip_suffix(['.', ',']).unwrap_or(&w))
    };
    let named = |(i, w): (usize, &&str)| {
        re!(r"^\p{Lu}[\p{L}'’-]*\.?$").is_match(w) || i > 0 && i < last && PARTICLES.contains(w)
    };
    (2..=5).contains(&words.len()) && words.iter().enumerate().all(named) && !words.iter().any(|w| label(w))
}
