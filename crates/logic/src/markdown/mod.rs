mod destination;
mod fences;
mod front;
mod lists;
mod picture;
mod refs;
mod relink;
mod scan;
mod tables;
mod tag;
mod walk;
mod wiki;

pub use front::*;
pub use lists::*;
pub use picture::{Image, Size, images};
pub use refs::{Footnote, LinkStyle, Reading, Reference, read};
pub use relink::{relink, rewrite};
pub use tables::*;
pub use walk::{Line, lines as walk};
pub use wiki::WikiLink;

use std::{collections::HashSet, ops::Range};

use scan::{Found, What, scan_line};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Para,
    Heading(u8),
    Bullet,
    Ordered,
    Task(bool),
    Quote,
    Fence,
    Code,
    Rule,
    Table,
    Meta,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Link {
    Wiki(String),
    File(String),
    Url(String),
    Tag(String),
}

pub const BOLD: u16 = 1;
pub const ITALIC: u16 = 2;
pub const CODE: u16 = 4;
pub const STRIKE: u16 = 8;
pub const DIM: u16 = 16;
pub const LINK: u16 = 32;
pub const TAG: u16 = 64;
pub const MARK: u16 = 128;
pub const HIGHLIGHT: u16 = 2048;
pub const UNDER: u16 = 4096;
pub const QUIET: u16 = 8192;
pub const KEYWORD: u16 = 256;
pub const STRING: u16 = 512;
pub const NUMBER: u16 = 1024;

pub const INDENT: &str = "    ";

fn indent_len(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

pub fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

pub fn is_mermaid_fence(line: &str) -> bool {
    is_fence(line)
        && line
            .trim_start()
            .trim_start_matches('`')
            .split_whitespace()
            .next()
            .is_some_and(|w| w.eq_ignore_ascii_case("mermaid"))
}

pub fn is_table_line(line: &str) -> bool {
    line[indent_len(line)..].starts_with('|')
}

pub fn count_fences_and_dollars(text: &str) -> (usize, usize) {
    let line_start = |at: usize| text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line_end = |at: usize| text[at..].find('\n').map_or(text.len(), |i| at + i);
    let (mut fences, mut last) = (0, usize::MAX);
    for (at, _) in text.match_indices("```") {
        let start = line_start(at);
        if start != last && text[start..at].chars().all(char::is_whitespace) {
            fences += 1;
            last = start;
        }
    }
    let (mut dollars, mut last) = (0, usize::MAX);
    for (at, _) in text.match_indices("$$") {
        let start = line_start(at);
        if start != last && text[start..line_end(at)].trim() == "$$" {
            dollars += 1;
            last = start;
        }
    }
    (fences, dollars)
}

pub fn classify(line: &str, in_code: bool) -> (Kind, usize) {
    let indent = indent_len(line);
    let rest = &line[indent..];
    if rest.starts_with("```") {
        return (Kind::Fence, line.len());
    }
    if in_code {
        return (Kind::Code, 0);
    }
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        return (Kind::Heading(hashes as u8), indent + hashes + 1);
    }
    let t = rest.trim_end();
    if t.len() >= 3 && ['-', '*', '_'].iter().any(|&c| t.chars().all(|x| x == c)) {
        return (Kind::Rule, line.len());
    }
    if rest.starts_with('|') {
        return (Kind::Table, 0);
    }
    if let Some(quoted) = rest.strip_prefix('>') {
        return (Kind::Quote, indent + 1 + usize::from(quoted.starts_with(' ')));
    }
    let b = rest.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        let after = &rest[2..];
        if after.starts_with("[ ] ") {
            return (Kind::Task(false), indent + 6);
        }
        if after.starts_with("[x] ") || after.starts_with("[X] ") {
            return (Kind::Task(true), indent + 6);
        }
        return (Kind::Bullet, indent + 2);
    }
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits) && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") ")) {
        return (Kind::Ordered, indent + digits + 2);
    }
    (Kind::Para, 0)
}

pub fn is_url(text: &str) -> bool {
    let known =
        ["http://", "https://", "mailto:", "file://"].iter().any(|p| text.len() > p.len() && text.starts_with(p));
    known && !text.contains(char::is_whitespace)
}

pub fn web_link(rest: &str) -> Option<(Range<usize>, Range<usize>)> {
    if !rest.starts_with('[') {
        return None;
    }
    destination::bracketed(rest, false).map(|(parts, _)| (parts.text, parts.address))
}

pub fn links(line: &str) -> Vec<(Range<usize>, Link)> {
    let read = |found: Found| match &found.what {
        What::Image(parts) => {
            let at = parts.address.clone();
            is_url(&line[at.clone()]).then(|| (at.clone(), Link::Url(line[at].to_string())))
        }
        _ => Some((found.at.clone(), link(line, found)?)),
    };
    scan_line(line).into_iter().filter_map(read).collect()
}

fn link(line: &str, found: Found) -> Option<Link> {
    let written = &line[found.at];
    Some(match found.what {
        What::Wiki => {
            let link = WikiLink::parse(&written[2..written.len() - 2]);
            match (link.target(), link.anchor()) {
                ("", Some(anchor)) => Link::Wiki(format!("#{anchor}")),
                (target, _) => Link::Wiki(target.to_string()),
            }
        }
        What::Link(parts) => {
            let address = &line[parts.address];
            if is_url(address) {
                return Some(Link::Url(address.to_string()));
            }
            if destination::is_outside(address) {
                return None;
            }
            let (path, anchor) = destination::decode(address);
            Link::File(anchor.map_or(path.to_string(), |anchor| format!("{path}#{anchor}")))
        }
        What::Url => Link::Url(written.to_string()),
        What::Tag => Link::Tag(written[1..].to_lowercase()),
        _ => return None,
    })
}

fn boxes(line: &str, from: usize) -> impl Iterator<Item = Range<usize>> + '_ {
    let b = line.as_bytes();
    (from..b.len().saturating_sub(2)).filter_map(move |i| {
        let token = b[i] == b'[' && matches!(b[i + 1], b' ' | b'x' | b'X') && b[i + 2] == b']';
        let open = i == 0 || matches!(b[i - 1], b' ' | b'\t' | b'|');
        let shut = i + 3 == b.len() || matches!(b[i + 3], b' ' | b'\t' | b'|');
        (token && open && shut).then_some(i..i + 3)
    })
}

pub fn checkboxes(line: &str, from: usize) -> Vec<Range<usize>> {
    let mut flags = vec![0u16; line.len()];
    inline(line, from, &mut flags);
    boxes(line, from).filter(|r| flags[r.start] & CODE == 0).collect()
}

pub const MARKS: [&str; 5] = ["yellow", "green", "blue", "pink", "purple"];

fn mark_tag(rest: &str, closing: bool) -> Option<usize> {
    if closing {
        return rest.starts_with("</mark>").then_some(7);
    }
    let end = rest.strip_prefix("<mark")?.find('>')? + 6;
    let tag = &rest[..end];
    (tag == "<mark>" || MARKS.iter().any(|name| tag == format!("<mark class=\"{name}\">"))).then_some(end)
}

fn mark_color(open: &str) -> usize {
    MARKS.iter().position(|name| open == format!("<mark class=\"{name}\">")).unwrap_or(0)
}

pub fn mark_signs(color: usize) -> (String, &'static str) {
    match color {
        0 => ("==".into(), "=="),
        _ => (format!("<mark class=\"{}\">", MARKS[color.min(MARKS.len() - 1)]), "</mark>"),
    }
}

pub fn inline(line: &str, from: usize, flags: &mut [u16]) {
    emphasis(line, from, flags);
    let b = line.as_bytes();
    for r in boxes(line, from) {
        if flags[r.start] & CODE == 0 {
            let checked = if b[r.start + 1] == b' ' { 0 } else { BOLD };
            flags[r.clone()].iter_mut().for_each(|f| *f |= MARK | checked);
        }
    }
    links_and_comments(line, from, flags);
}

pub fn emphasis(line: &str, from: usize, flags: &mut [u16]) {
    let b = line.as_bytes();
    let alnum = |i: Option<usize>| i.and_then(|i| b.get(i)).is_some_and(u8::is_ascii_alphanumeric);
    let mut active = 0u16;
    let mut tagged = false;
    let mut i = from;
    while i < b.len() {
        let rest = &line[i..];
        if b[i] == b'`'
            && let Some(end) = rest[1..].find('`')
        {
            flags[i] |= DIM;
            flags[i + 1 + end] |= DIM;
            flags[i + 1..i + 1 + end].iter_mut().for_each(|f| *f |= CODE);
            i += end + 2;
            continue;
        }
        let (n, flag) = if rest.starts_with("**") {
            (2, BOLD)
        } else if rest.starts_with("~~") {
            (2, STRIKE)
        } else if let Some(n) =
            if active & HIGHLIGHT != 0 { mark_tag(rest, true).filter(|_| tagged) } else { mark_tag(rest, false) }
        {
            (n, HIGHLIGHT)
        } else if rest.starts_with("==") && !(tagged && active & HIGHLIGHT != 0) {
            (2, HIGHLIGHT)
        } else if rest.starts_with("<u>") && active & UNDER == 0 {
            (3, UNDER)
        } else if rest.starts_with("</u>") && active & UNDER != 0 {
            (4, UNDER)
        } else if b[i] == b'*' || b[i] == b'_' {
            (1, ITALIC)
        } else {
            (0, 0)
        };
        if flag != 0 {
            let underscore = b[i] == b'_';
            let sound = |at: usize| b.get(at.wrapping_sub(1)) != Some(&b'{') && b.get(at + 2) != Some(&b'}');
            let ok = if flag == UNDER {
                n == 4 || rest[n..].contains("</u>")
            } else if flag == HIGHLIGHT && rest.starts_with('<') {
                active & flag != 0 || rest[n..].contains("</mark>")
            } else if flag == HIGHLIGHT {
                if active & flag == 0 {
                    !alnum(i.checked_sub(1))
                        && sound(i)
                        && rest[2..].chars().next().is_some_and(|c| !c.is_whitespace() && c != '=')
                        && rest[2..].match_indices("==").any(|(j, _)| sound(i + 2 + j) && !alnum(Some(i + 4 + j)))
                } else {
                    sound(i) && !alnum(Some(i + 2))
                }
            } else if active & flag == 0 {
                rest[n..].chars().next().is_some_and(|c| !c.is_whitespace())
                    && rest[n..].contains(&rest[..n])
                    && !(underscore && alnum(i.checked_sub(1)))
            } else {
                !(underscore && alnum(Some(i + 1)))
            };
            if ok {
                flags[i..i + n].iter_mut().for_each(|f| *f |= DIM | active);
                if flag == HIGHLIGHT && active & flag == 0 {
                    tagged = rest.starts_with('<');
                }
                active ^= flag;
                i += n;
                continue;
            }
        }
        let n = rest.chars().next().map_or(1, char::len_utf8);
        flags[i..i + n].iter_mut().for_each(|f| *f |= active);
        i += n;
    }
}

fn links_and_comments(line: &str, from: usize, flags: &mut [u16]) {
    for (r, link) in links(line) {
        if r.start < from {
            continue;
        }
        match link {
            Link::Tag(_) => flags[r].iter_mut().for_each(|f| *f |= TAG),
            Link::Url(_) | Link::File(_) => match web_link(&line[r.start..]) {
                Some((text, address)) => {
                    flags[r.clone()].iter_mut().for_each(|f| *f |= DIM);
                    flags[r.start + text.start..r.start + text.end].iter_mut().for_each(|f| *f = *f & !DIM | LINK);
                    flags[r.start + address.start..r.start + address.end].iter_mut().for_each(|f| *f |= QUIET);
                }
                None => flags[r].iter_mut().for_each(|f| *f |= LINK),
            },
            Link::Wiki(_) => {
                flags[r.start..r.start + 2].iter_mut().for_each(|f| *f |= DIM);
                flags[r.end - 2..r.end].iter_mut().for_each(|f| *f |= DIM);
                flags[r.start + 2..r.end - 2].iter_mut().for_each(|f| *f |= LINK);
            }
        }
    }
    for (whole, noted, said) in comments(line) {
        if whole.start < from || flags[whole.start] & CODE != 0 {
            continue;
        }
        flags[whole.start..noted.start].fill(DIM);
        flags[noted.end..whole.end].fill(DIM);
        flags[said].fill(DIM | ITALIC | QUIET);
    }
}

pub fn highlights(line: &str, table: bool) -> Vec<(Range<usize>, usize)> {
    let mut found = Vec::new();
    if !line.contains("==") && !line.contains("<mark") {
        return found;
    }
    let pieces: Vec<Range<usize>> =
        if table { cells(line) } else { std::iter::once(classify(line, false).1..line.len()).collect() };
    for piece in pieces {
        let f = flags(&line[piece.clone()], 0);
        let mut i = 0;
        while i < f.len() {
            if f[i] & HIGHLIGHT == 0 {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < f.len() && f[j] & HIGHLIGHT != 0 {
                j += 1;
            }
            let mut end = j;
            while end > i && f[end - 1] & DIM != 0 {
                end -= 1;
            }
            if end > i {
                let before = &line[piece.start..piece.start + i];
                let color =
                    before.rfind("<mark").filter(|_| before.ends_with('>')).map_or(0, |m| mark_color(&before[m..]));
                found.push((piece.start + i..piece.start + end, color));
            }
            i = j;
        }
    }
    found
}

pub fn tags(line: &str, table: bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if !line.contains('#') {
        return found;
    }
    let pieces: Vec<Range<usize>> =
        if table { cells(line) } else { std::iter::once(classify(line, false).1..line.len()).collect() };
    for piece in pieces {
        let f = flags(&line[piece.clone()], 0);
        let mut i = 0;
        while i < f.len() {
            if f[i] & TAG == 0 || f[i] & CODE != 0 {
                i += 1;
                continue;
            }
            let j = (i..f.len()).find(|&j| f[j] & TAG == 0 || f[j] & CODE != 0).unwrap_or(f.len());
            found.push(piece.start + i..piece.start + j);
            i = j;
        }
    }
    found
}

pub const STYLES: [u16; 6] = [BOLD, ITALIC, UNDER, STRIKE, HIGHLIGHT, CODE];

pub fn delimiters(flag: u16) -> &'static [(&'static str, &'static str)] {
    match flag {
        BOLD => &[("**", "**")],
        ITALIC => &[("*", "*"), ("_", "_")],
        STRIKE => &[("~~", "~~")],
        HIGHLIGHT => &[("==", "==")],
        UNDER => &[("<u>", "</u>")],
        CODE => &[("`", "`")],
        _ => &[],
    }
}

pub fn flags(line: &str, from: usize) -> Vec<u16> {
    let mut flags = vec![0u16; line.len()];
    inline(line, from.min(line.len()), &mut flags);
    flags
}

pub fn unmark(line: &str, flags: &[u16], sel: Range<usize>, flag: u16) -> Option<(Range<usize>, Range<usize>)> {
    let has = |i: usize| flags.get(i).is_some_and(|f| f & flag != 0);
    let pivot = if sel.is_empty() {
        let at = sel.start;
        let touching = [Some(at), at.checked_sub(1)].into_iter().flatten().find(|&i| has(i) && flags[i] & DIM == 0);
        match touching {
            Some(i) => i,
            None => {
                return delimiters(flag).iter().find_map(|(open, close)| {
                    (line[..at].ends_with(open) && line[at..].starts_with(close))
                        .then(|| (at - open.len()..at, at..at + close.len()))
                });
            }
        }
    } else {
        let mut text = sel.clone().filter(|&i| flags[i] & DIM == 0).peekable();
        text.peek()?;
        if !text.all(has) {
            return None;
        }
        sel.clone().find(|&i| flags[i] & DIM == 0)?
    };
    let (mut s, mut e) = (pivot, pivot + 1);
    while s > 0 && has(s - 1) {
        s -= 1;
    }
    while e < line.len() && has(e) {
        e += 1;
    }
    let mut signs: Vec<(String, &str)> =
        delimiters(flag).iter().map(|(open, close)| (open.to_string(), *close)).collect();
    if flag == HIGHLIGHT
        && let Some(m) = line[..s].rfind("<mark")
        && mark_tag(&line[m..], false) == Some(s - m)
    {
        signs.push((line[m..s].to_string(), "</mark>"));
    }
    signs.iter().find_map(|(open, close)| {
        let inside =
            e >= close.len() && line[..e].ends_with(close) && flags[e - close.len()..e].iter().all(|f| f & DIM != 0);
        [inside.then(|| e - close.len()), Some(e)].into_iter().flatten().find_map(|end| {
            (line[..s].ends_with(open.as_str()) && line[end..].starts_with(close))
                .then(|| (s - open.len()..s, end..end + close.len()))
        })
    })
}

const KEYWORDS: &[&str] = &[
    "False",
    "None",
    "Self",
    "True",
    "and",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "def",
    "default",
    "defer",
    "do",
    "done",
    "elif",
    "else",
    "end",
    "enum",
    "except",
    "export",
    "extends",
    "false",
    "fi",
    "final",
    "finally",
    "fn",
    "for",
    "from",
    "func",
    "function",
    "go",
    "if",
    "impl",
    "import",
    "in",
    "interface",
    "is",
    "lambda",
    "let",
    "loop",
    "match",
    "mod",
    "mut",
    "namespace",
    "new",
    "nil",
    "not",
    "null",
    "or",
    "package",
    "private",
    "protected",
    "pub",
    "public",
    "return",
    "self",
    "static",
    "struct",
    "super",
    "switch",
    "then",
    "this",
    "throw",
    "trait",
    "true",
    "try",
    "type",
    "use",
    "using",
    "var",
    "void",
    "where",
    "while",
    "with",
    "yield",
];

pub fn code(line: &str, lang: &str, flags: &mut [u16]) {
    let comment = match lang {
        "py" | "python" | "sh" | "bash" | "zsh" | "fish" | "shell" | "yaml" | "yml" | "toml" | "rb" | "ruby" | "r"
        | "perl" | "make" | "makefile" | "dockerfile" | "conf" | "ini" | "nix" | "elixir" => "#",
        "sql" | "lua" | "haskell" | "hs" | "elm" | "ada" => "--",
        _ => "//",
    };
    let rust = matches!(lang, "rs" | "rust");
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        if rest.starts_with(comment) {
            flags[i..].fill(DIM | ITALIC | QUIET);
            return;
        }
        let c = rest.chars().next().unwrap();
        let (n, flag) = if matches!(c, '"' | '\'' | '`') {
            let mut end = None;
            let mut escaped = false;
            for (j, x) in rest.char_indices().skip(1) {
                if !escaped && x == c {
                    end = Some(j + 1);
                    break;
                }
                escaped = !escaped && x == '\\';
            }
            match end {
                Some(n) if rust && c == '\'' && rest[..n].chars().count() > 3 && !rest[1..].starts_with('\\') => (1, 0),
                Some(n) => (n, STRING),
                None if c == '"' => (rest.len(), STRING),
                None => (1, 0),
            }
        } else if c.is_alphabetic() || c == '_' {
            let n = rest.find(|x: char| !x.is_alphanumeric() && x != '_').unwrap_or(rest.len());
            (n, if KEYWORDS.contains(&&rest[..n]) { KEYWORD } else { 0 })
        } else if c.is_ascii_digit() {
            let n = rest.find(|x: char| !x.is_ascii_alphanumeric() && x != '.' && x != '_').unwrap_or(rest.len());
            (n, NUMBER)
        } else {
            (c.len_utf8(), 0)
        };
        flags[i..i + n].fill(flag);
        i += n;
    }
}

pub fn code_block(text: &str, at: usize) -> Option<Range<usize>> {
    let mut open = None;
    let mut offset = 0;
    for line in text.split('\n') {
        if is_fence(line) {
            match open.take() {
                Some(start) if (start..offset).contains(&at) => return Some(start..offset - 1),
                Some(_) => {}
                None => open = Some(offset + line.len() + 1),
            }
        }
        offset += line.len() + 1;
    }
    None
}

const SYMBOLS: &[(&str, &str)] =
    &[("<->", "↔"), ("<=>", "⇔"), ("->", "→"), ("<-", "←"), ("=>", "⇒"), ("!=", "≠"), ("<=", "≤"), (">=", "≥")];

pub fn symbols(line: &str, from: usize, flags: &[u16]) -> Vec<(usize, usize, &'static str)> {
    let b = line.as_bytes();
    let glued = |i: Option<usize>| i.and_then(|i| b.get(i)).is_some_and(|c| b"-=<>!".contains(c));
    let mut out = Vec::new();
    let mut i = from;
    while i < b.len() {
        let found = SYMBOLS.iter().find(|(ascii, _)| {
            b[i..].starts_with(ascii.as_bytes())
                && flags[i..i + ascii.len()].iter().all(|f| f & (CODE | LINK) == 0)
                && !glued(i.checked_sub(1))
                && !glued(Some(i + ascii.len()))
        });
        match found {
            Some((ascii, sign)) => {
                out.push((i, ascii.len(), *sign));
                i += ascii.len();
            }
            None => i += 1,
        }
    }
    out
}

pub fn image(line: &str) -> Option<Image> {
    images(line).into_iter().next()
}

pub fn math(line: &str) -> Option<(Range<usize>, &str, bool)> {
    let mut from = 0;
    while let Some(i) = line[from..].find('$') {
        let start = from + i;
        let n = if line[start..].starts_with("$$") { 2 } else { 1 };
        let body = &line[start + n..];
        if let Some(len) = body.find(&"$$"[..n])
            && len > 0
            && (n == 2
                || !(body.starts_with(' ')
                    || body[..len].ends_with(' ')
                    || body[len + 1..].starts_with(|c: char| c.is_ascii_digit())))
        {
            return Some((start..start + len + 2 * n, body[..len].trim(), n == 2));
        }
        from = start + n;
    }
    None
}

pub fn index(text: &str) -> (Vec<String>, Vec<String>) {
    let reading = read(text);
    let (mut tags, mut known) = (Vec::new(), HashSet::new());
    let written = reading.tags.into_iter().map(|tag| text[tag].trim_start_matches('#').to_lowercase());
    for tag in front_tags(text).into_iter().chain(written) {
        if known.insert(tag.to_lowercase()) {
            tags.push(tag);
        }
    }
    let (mut links, mut known) = (Vec::new(), HashSet::new());
    for link in reading.references.iter().filter(|link| !link.property) {
        let name = match link.style {
            LinkStyle::Wiki => &link.target,
            LinkStyle::Markdown => link.target.rsplit('/').next().unwrap_or_default(),
        };
        let name = name.to_lowercase();
        if !name.is_empty() && known.insert(name.clone()) {
            links.push(name);
        }
    }
    (tags, links)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fold {
    Fixed,
    Open,
    Closed,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Callout {
    pub label: Range<usize>,
    pub kind: Range<usize>,
    pub fold: Fold,
    pub title: Range<usize>,
}

pub fn callout_parts(line: &str) -> Option<Callout> {
    let open = line.find('>')? + 1;
    let open = open + indent_len(&line[open..]);
    let inside = line[open..].strip_prefix("[!")?;
    let close = open + 2 + inside.find(']')?;
    let kind = line[open + 2..close].find('|').map_or(close, |bar| open + 2 + bar);
    let (fold, from) = match line.as_bytes().get(close + 1) {
        Some(b'-') => (Fold::Closed, close + 2),
        Some(b'+') => (Fold::Open, close + 2),
        _ => (Fold::Fixed, close + 1),
    };
    let title = &line[from..];
    let start = from + title.len() - title.trim_start().len();
    let title = start..start + title.trim().len();
    Some(Callout { label: open..close + 1, kind: open + 2..kind, fold, title })
}

pub fn callout(line: &str) -> Option<Range<usize>> {
    callout_parts(line).map(|callout| callout.label)
}

pub fn headings(text: &str) -> Vec<(u8, &str, usize)> {
    let meta = front_matter(text);
    let mut found = Vec::new();
    for l in walk(&text[meta..]).filter(Line::outside) {
        if let (Kind::Heading(_), marker) = classify(l.text, false) {
            let level = l.text.trim_start().bytes().take_while(|&b| b == b'#').count() as u8;
            found.push((level, l.text[marker..].trim(), meta + l.at));
        }
    }
    found
}

pub fn comments(line: &str) -> Vec<(Range<usize>, Range<usize>, Range<usize>)> {
    let (mut found, mut from) = (Vec::new(), 0);
    while let Some(open) = line[from..].find("{==").map(|i| i + from) {
        let Some(mid) = line[open + 3..].find("==}{>>").map(|i| i + open + 3) else { break };
        let Some(end) = line[mid + 6..].find("<<}").map(|i| i + mid + 6) else { break };
        found.push((open..end + 3, open + 3..mid, mid + 6..end));
        from = end + 3;
    }
    let full = found.len();
    from = 0;
    while let Some(open) = line[from..].find("{>>").map(|i| i + from) {
        let Some(end) = line[open + 3..].find("<<}").map(|i| i + open + 3) else { break };
        if !found[..full].iter().any(|(whole, ..)| whole.contains(&open)) {
            found.push((open..end + 3, open..open, open + 3..end));
        }
        from = end + 3;
    }
    found.sort_by_key(|(whole, ..)| whole.start);
    found
}

pub fn comment_on(passage: &str, said: &str) -> String {
    format!("{{=={passage}==}}{{>>{said}<<}}")
}

#[derive(Debug, PartialEq)]
pub struct Note<'a> {
    pub noted: &'a str,
    pub said: &'a str,
    pub at: usize,
    pub inside: usize,
    pub end: usize,
    pub scope: Option<Scope>,
}

pub fn column_letters(c: usize) -> String {
    let (mut n, mut name) = (c + 1, String::new());
    while n > 0 {
        name.insert(0, (b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    name
}

pub fn all_comments(text: &str) -> Vec<Note<'_>> {
    if !text.contains("{==") && !text.contains("{>>") {
        return Vec::new();
    }
    let (mut found, mut row) = (Vec::new(), None::<usize>);
    for Line { at, text: line, fence, code, .. } in walk(text) {
        if fence {
            row = None;
        } else if !code {
            row = line.trim_start().starts_with('|').then(|| row.map_or(0, |r| r + 1));
            let cells = row.map(|_| cells(line));
            for (whole, noted, said) in comments(line) {
                let mut note = Note {
                    noted: &line[noted.clone()],
                    said: &line[said.clone()],
                    at: at + whole.start,
                    inside: at + said.start,
                    end: at + whole.end,
                    scope: None,
                };
                if let Some(cells) = &cells {
                    let c = cells.iter().rposition(|cell| cell.start <= whole.start).unwrap_or(0);
                    note.scope =
                        row.map(|r| if r == 0 { Scope::Header(c) } else { Scope::Cell(c, r.saturating_sub(1)) });
                } else if noted.start == whole.start
                    && let Some((scope, rest)) = Scope::parse(note.said)
                {
                    note.scope = Some(scope);
                    note.said = rest;
                }
                found.push(note);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
