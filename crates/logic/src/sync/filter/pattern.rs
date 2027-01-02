use crate::lang::tr;

pub(super) const NOTHING: &str = r"[^\x00-\x{10FFFF}]";

const LONGEST: usize = 1000;

const DEEPEST: usize = 50;

#[derive(Debug)]
pub(super) struct Pattern {
    pub hits: String,
    pub reach: String,
    pub whole: bool,
}

enum Part {
    Folders,
    Name(String),
}

pub(super) fn read(text: &str) -> Result<Pattern, &'static str> {
    if text.chars().count() > LONGEST {
        return Err(tr("the pattern is too long", "le motif est trop long"));
    }
    let inside = text.ends_with('/');
    let body = text.trim_end_matches('/');
    let tied = body.contains('/');
    let body = body.strip_prefix('/').unwrap_or(body);
    let names: Vec<&str> = body.split('/').collect();
    if names.iter().any(|name| ["", ".", ".."].contains(name)) {
        return Err(tr("the pattern names no file", "le motif ne désigne aucun fichier"));
    }
    if names.len() > DEEPEST {
        return Err(tr("the pattern is too long", "le motif est trop long"));
    }
    let end = names.len() - 1;
    let parts = names.iter().enumerate().map(|(i, name)| match *name {
        "**" if i < end => Ok(Part::Folders),
        name => part(name).map(Part::Name),
    });
    let parts = parts.collect::<Result<Vec<_>, _>>()?;
    let any = names[end].chars().all(|c| c == '*');
    Ok(Pattern { hits: hits(&parts, tied, inside), reach: reach(&parts, tied), whole: inside || any })
}

fn hits(parts: &[Part], tied: bool, inside: bool) -> String {
    let mut out = String::from(if tied { "(?s)^" } else { "(?s)^(?:.*/)?" });
    for (i, part) in parts.iter().enumerate() {
        match part {
            Part::Folders => out.push_str("(?:.*/)?"),
            Part::Name(name) => {
                out.push_str(name);
                out.push_str(if i + 1 < parts.len() { "/" } else { "" });
            }
        }
    }
    out.push_str(if inside { "/" } else { "(?:/|$)" });
    out
}

fn reach(parts: &[Part], tied: bool) -> String {
    let mut out = String::from("(?s)^");
    if !tied {
        return out;
    }
    let mut open = 0;
    for (i, part) in parts.iter().enumerate() {
        match part {
            Part::Folders => {
                out.push_str(if i == 0 { "" } else { "(?:$|/)" });
                out.push_str(&")".repeat(open));
                return out;
            }
            Part::Name(name) => {
                out.push_str(if i == 0 { "(?:$|" } else { "(?:$|/" });
                out.push_str(name);
                open += 1;
            }
        }
    }
    out.push_str("(?:$|/)");
    out.push_str(&")".repeat(open));
    out
}

fn part(text: &str) -> Result<String, &'static str> {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                while chars.next_if_eq(&'*').is_some() {}
                out.push_str("[^/]*");
            }
            '?' => out.push_str("[^/]"),
            '[' => out.push_str(&class(&mut chars)?),
            '{' => {
                return Err(tr(
                    "{a,b} is not understood: write one line for each, or \\{ for the character",
                    "{a,b} n'est pas compris : écrivez une ligne pour chacun, ou \\{ pour le caractère",
                ));
            }
            '\\' => push(&mut out, escaped(chars.next())?),
            c => push(&mut out, c),
        }
    }
    Ok(out)
}

fn push(out: &mut String, c: char) {
    out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4])));
}

fn escaped(c: Option<char>) -> Result<char, &'static str> {
    c.filter(|c| " \\#!*?[]{}-^:$~".contains(*c)).ok_or(tr(
        "\\ goes before a character like * or [: folders are separated by /",
        "\\ se place devant un caractère comme * ou [ : les dossiers sont séparés par /",
    ))
}

fn class(chars: &mut std::iter::Peekable<std::str::Chars>) -> Result<String, &'static str> {
    let wrong = tr(
        "the brackets are not right: write [abc], [a-z] or \\[ for the character",
        "les crochets sont incorrects : écrivez [abc], [a-z] ou \\[ pour le caractère",
    );
    let negated = chars.next_if(|c| ['!', '^'].contains(c)).is_some();
    let mut ranges = String::new();
    loop {
        let from = match chars.next().ok_or(wrong)? {
            ']' if !ranges.is_empty() => break,
            '[' if chars.peek() == Some(&':') => return Err(wrong),
            '\\' => escaped(chars.next())?,
            c => c,
        };
        push(&mut ranges, from);
        let mut ahead = chars.clone();
        if ahead.next() == Some('-') && ahead.peek().is_some_and(|c| *c != ']') {
            *chars = ahead;
            let to = match chars.next().ok_or(wrong)? {
                '\\' => escaped(chars.next())?,
                c => c,
            };
            if to < from {
                return Err(wrong);
            }
            ranges.push('-');
            push(&mut ranges, to);
        }
    }
    Ok(if negated { format!("[^/{ranges}]") } else { format!("[[{ranges}]&&[^/]]") })
}
