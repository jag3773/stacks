//! Records as BibLaTeX or BibTeX entries.

use crate::{
    citation::{CslDate, CslItem, CslName},
    js::{collapse_space, re},
};

/// The type of an entry, in BibLaTeX and in BibTeX.
fn entry_type(kind: &str, biblatex: bool) -> &'static str {
    match (kind, biblatex) {
        ("book", _) => "book",
        ("chapter", _) => "incollection",
        ("article-journal" | "article-magazine" | "article-newspaper", _) => "article",
        ("paper-conference", _) => "inproceedings",
        ("report", true) => "report",
        ("report", false) => "techreport",
        ("thesis", true) => "thesis",
        ("thesis", false) => "phdthesis",
        ("webpage", true) => "online",
        ("software", true) => "software",
        ("motion_picture", true) => "video",
        ("song", true) => "audio",
        ("entry-encyclopedia", true) => "inreference",
        ("graphic", true) => "artwork",
        _ => "misc",
    }
}

/// The text with LaTeX's special characters escaped, on one line. Other alphabets are kept: BibLaTeX and
/// Biber read UTF-8.
pub fn tex(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\textbackslash{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '{' | '}' | '&' | '%' | '$' | '#' | '_' => out.extend(['\\', c]),
            _ => out.push(c),
        }
    }
    collapse_space(&out)
}

/// A title whose words with two capitals ("NASA", "R&D", "McDonald") are in braces, or a style would write
/// them in lowercase.
fn tex_title(s: &str) -> String {
    let word = |w: &str| {
        let text = re!(r"\\[a-z]+\{\}|\\.").replace_all(w, "");
        if text.chars().filter(char::is_ascii_uppercase).count() > 1 { format!("{{{w}}}") } else { w.to_string() }
    };
    tex(s).split(' ').map(word).collect::<Vec<_>>().join(" ")
}

fn tex_name(n: &CslName) -> String {
    if let Some(literal) = &n.literal {
        return format!("{{{}}}", tex(literal));
    }
    let family: Vec<&str> = [&n.non_dropping_particle, &n.family].into_iter().filter_map(|p| p.as_deref()).collect();
    let mut parts = vec![tex(&family.join(" "))];
    parts.extend([&n.suffix, &n.given].into_iter().flatten().map(|part| tex(part)));
    parts.join(", ")
}

fn names(list: &Option<Vec<CslName>>) -> Option<String> {
    Some(list.as_ref()?.iter().map(tex_name).collect::<Vec<_>>().join(" and "))
}

fn iso_date(date: &Option<CslDate>) -> Option<String> {
    let parts = date.as_ref()?.parts().iter().enumerate();
    Some(parts.map(|(i, n)| if i == 0 { n.to_string() } else { format!("{n:02}") }).collect::<Vec<_>>().join("-"))
}

fn entry(item: &CslItem, biblatex: bool) -> String {
    let kind = entry_type(&item.kind, biblatex);
    // The name of a field in BibLaTeX, and in BibTeX; the fields only BibLaTeX has.
    let either = |latex: &'static str, tex: &'static str| if biblatex { latex } else { tex };
    let latex_only = |value: Option<String>| value.filter(|_| biblatex);
    let text = |value: &Option<String>| value.as_deref().map(tex);
    // DOIs and URLs are read as they are: not escaped, only kept free of braces.
    let verbatim = |value: &Option<String>| value.as_ref().map(|v| v.replace(['{', '}'], ""));
    let container = match kind {
        "article" => either("journaltitle", "journal"),
        "incollection" | "inproceedings" | "inreference" => "booktitle",
        "online" => "organization",
        _ => "howpublished",
    };
    let publisher = match kind {
        "phdthesis" => "school",
        "thesis" | "report" | "techreport" => "institution",
        _ => "publisher",
    };
    let part = |i: usize| item.issued.as_ref()?.parts().get(i).map(i32::to_string).filter(|_| !biblatex);
    let pages = item.page.as_ref().map(|p| tex(&re!(r"\s*[-–—]+\s*").replace_all(p, "--")));
    let fields = [
        ("author", names(&item.author)),
        ("editor", names(&item.editor)),
        ("translator", latex_only(names(&item.translator))),
        ("title", item.title.as_deref().map(tex_title)),
        (container, text(&item.container_title)),
        ("date", latex_only(iso_date(&item.issued))),
        ("year", part(0)),
        ("month", part(1)),
        ("volume", text(&item.volume)),
        ("number", text(&item.issue)),
        ("pages", pages),
        ("edition", text(&item.edition)),
        ("series", text(&item.collection_title)),
        (publisher, text(&item.publisher)),
        (either("location", "address"), text(&item.publisher_place)),
        ("isbn", text(&item.isbn)),
        ("issn", text(&item.issn)),
        ("doi", verbatim(&item.doi)),
        ("url", verbatim(&item.url)),
        ("urldate", latex_only(iso_date(&item.accessed))),
        (either("langid", "language"), text(&item.language)),
        ("abstract", text(&item.summary)),
    ];
    let filled = fields.into_iter().filter_map(|(name, value)| Some((name, value.filter(|v| !v.is_empty())?)));
    let body: Vec<String> = filled.map(|(name, value)| format!("  {name} = {{{value}}},")).collect();
    format!("@{kind}{{{},\n{}\n}}", item.id, body.join("\n"))
}

/// The records as BibLaTeX, or else as BibTeX.
pub fn to_bib(items: &[CslItem], biblatex: bool) -> String {
    let entries: Vec<String> = items.iter().map(|item| entry(item, biblatex)).collect();
    if entries.is_empty() { String::new() } else { entries.join("\n\n") + "\n" }
}
