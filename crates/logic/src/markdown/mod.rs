//! Line-by-line Markdown analysis: pure functions, no dependency on the UI.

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
    /// Line of the front matter block: neither heading nor rule, whatever it contains.
    Meta,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Link {
    /// The note a wikilink names; `#Heading` for a link inside the note.
    Wiki(String),
    /// The file a Markdown link names, `../folder/note.md#Heading`, its `%20` read as spaces.
    File(String),
    Url(String),
    Tag(String),
}

// Inline styles, one word of flags per byte of text.
pub const BOLD: u16 = 1;
pub const ITALIC: u16 = 2;
pub const CODE: u16 = 4;
pub const STRIKE: u16 = 8;
pub const DIM: u16 = 16;
pub const LINK: u16 = 32;
pub const TAG: u16 = 64;
pub const MARK: u16 = 128;
// Highlight `==text==` and underline `<u>text</u>` (Markdown has no underline: the HTML tag serves).
pub const HIGHLIGHT: u16 = 2048;
pub const UNDER: u16 = 4096;
// Text that steps back but is still read (front matter, the address of a link, comments): `DIM` for the
// rest of the code, drawn readable.
pub const QUIET: u16 = 8192;
// Code block coloring.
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

/// The line opens (or closes) a Mermaid block: a fence whose first word is `mermaid`, in any case.
pub fn is_mermaid_fence(line: &str) -> bool {
    is_fence(line)
        && line
            .trim_start()
            .trim_start_matches('`')
            .split_whitespace()
            .next()
            .is_some_and(|w| w.eq_ignore_ascii_case("mermaid"))
}

/// The line is a table line: `classify(line, false)` calls it `Kind::Table`, without the rest of the work.
pub fn is_table_line(line: &str) -> bool {
    line[indent_len(line)..].starts_with('|')
}

/// Number of ``` fence lines and of lines reduced to `$$` in the text, without analysing it line by line:
/// we look for the patterns, which are rare, then look at the line where each one falls.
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

/// Kind of the line and length (in bytes) of its marker, indentation included.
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

/// An address that can be opened: a known protocol, then something, without a space.
pub fn is_url(text: &str) -> bool {
    let known =
        ["http://", "https://", "mailto:", "file://"].iter().any(|p| text.len() > p.len() && text.starts_with(p));
    known && !text.contains(char::is_whitespace)
}

/// If `rest` starts with a `[text](address)` link: the range of the text and that of the address, which leads to
/// the web or to a file of the vault.
pub fn web_link(rest: &str) -> Option<(Range<usize>, Range<usize>)> {
    if !rest.starts_with('[') {
        return None;
    }
    destination::bracketed(rest, false).map(|(parts, _)| (parts.text, parts.address))
}

/// Links, URLs and tags of the line, with their byte range: what the editor draws and follows. The line is read on
/// its own; `read` knows the whole note.
pub fn links(line: &str) -> Vec<(Range<usize>, Link)> {
    let read = |found: Found| match &found.what {
        // The web address of a picture opens; the picture itself is `images`.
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

/// The `[ ]` and `[x]` of the line from byte `from`, alone between spaces, `|` or
/// the line's edges: not `[[ ]]`, not `[x](link)`, not `a[ ]`.
fn boxes(line: &str, from: usize) -> impl Iterator<Item = Range<usize>> + '_ {
    let b = line.as_bytes();
    (from..b.len().saturating_sub(2)).filter_map(move |i| {
        let token = b[i] == b'[' && matches!(b[i + 1], b' ' | b'x' | b'X') && b[i + 2] == b']';
        let open = i == 0 || matches!(b[i - 1], b' ' | b'\t' | b'|');
        let shut = i + 3 == b.len() || matches!(b[i + 3], b' ' | b'\t' | b'|');
        (token && open && shut).then_some(i..i + 3)
    })
}

/// The line's checkboxes, outside inline code.
pub fn checkboxes(line: &str, from: usize) -> Vec<Range<usize>> {
    let mut flags = vec![0u16; line.len()];
    inline(line, from, &mut flags);
    boxes(line, from).filter(|r| flags[r.start] & CODE == 0).collect()
}

/// Highlight colors: the name (the class of `<mark class="name">`), the first one is that of `==`.
pub const MARKS: [&str; 5] = ["yellow", "green", "blue", "pink", "purple"];

/// `<mark>` or `<mark class="name">` at the start of `rest` (name of a known color), or `</mark>` when
/// `closing`: its length.
fn mark_tag(rest: &str, closing: bool) -> Option<usize> {
    if closing {
        return rest.starts_with("</mark>").then_some(7);
    }
    let end = rest.strip_prefix("<mark")?.find('>')? + 6;
    let tag = &rest[..end];
    (tag == "<mark>" || MARKS.iter().any(|name| tag == format!("<mark class=\"{name}\">"))).then_some(end)
}

/// The number (in `MARKS`) of an opening `<mark>`'s color, 0 for `<mark>` and for `==`.
fn mark_color(open: &str) -> usize {
    MARKS.iter().position(|name| open == format!("<mark class=\"{name}\">")).unwrap_or(0)
}

/// How a highlight of color `color` is written: `(opening, closing)`.
pub fn mark_signs(color: usize) -> (String, &'static str) {
    match color {
        0 => ("==".into(), "=="),
        _ => (format!("<mark class=\"{}\">", MARKS[color.min(MARKS.len() - 1)]), "</mark>"),
    }
}

/// Fills `flags` with the inline styles of `line` from byte `from`: all of them.
pub fn inline(line: &str, from: usize, flags: &mut [u16]) {
    emphasis(line, from, flags);
    let b = line.as_bytes();
    // A `[ ]` or `[x]` checkbox: colored, bold once checked.
    for r in boxes(line, from) {
        if flags[r.start] & CODE == 0 {
            let checked = if b[r.start + 1] == b' ' { 0 } else { BOLD };
            flags[r.clone()].iter_mut().for_each(|f| *f |= MARK | checked);
        }
    }
    links_and_comments(line, from, flags);
}

/// Fills `flags` with the styles made by marks alone (`**`, `*`, `_`, `~~`, `==`, `<u>`, `<mark>`, backticks):
/// the marks are `DIM`. Texts that are not notes (a diagram's) read only this part.
pub fn emphasis(line: &str, from: usize, flags: &mut [u16]) {
    let b = line.as_bytes();
    let alnum = |i: Option<usize>| i.and_then(|i| b.get(i)).is_some_and(u8::is_ascii_alphanumeric);
    let mut active = 0u16;
    // The current highlight opened with `<mark>` (otherwise with `==`): it closes the same way.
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
            // `==`: not stuck to a word (`abc==` of an address), nor the `{==` `==}` of a comment.
            let sound = |at: usize| b.get(at.wrapping_sub(1)) != Some(&b'{') && b.get(at + 2) != Some(&b'}');
            let ok = if flag == UNDER {
                n == 4 || rest[n..].contains("</u>")
            } else if flag == HIGHLIGHT && rest.starts_with('<') {
                // `<mark>`: an opening one that has its closing one, or the closing one of the one that opened.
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

/// Links, tags and comments: what notes add to the styles of the marks.
fn links_and_comments(line: &str, from: usize, flags: &mut [u16]) {
    for (r, link) in links(line) {
        if r.start < from {
            continue;
        }
        match link {
            Link::Tag(_) => flags[r].iter_mut().for_each(|f| *f |= TAG),
            // `[text](address)`: the text is the link, the rest fades.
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
    // A comment: its text keeps its styles (the editor highlights it), the rest fades.
    for (whole, noted, said) in comments(line) {
        if whole.start < from || flags[whole.start] & CODE != 0 {
            continue;
        }
        flags[whole.start..noted.start].fill(DIM);
        flags[noted.end..whole.end].fill(DIM);
        flags[said].fill(DIM | ITALIC | QUIET);
    }
}

/// The highlighted spans of `line` (`==text==` or `<mark>`), without their marks, with their color (see
/// `MARKS`), for the editor to paint: the whole line after its bullet, or each cell for a table line.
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
            // The closing mark, and the marks of another style before it, do not carry the background.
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

/// The tags (`#word`) of a line outside inline code, as byte ranges: the passages the editor draws as pills.
/// `table`: the line is a table row, whose cells are read one by one.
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

/// The styles the formatting bar applies, in the order of its buttons.
pub const STYLES: [u16; 6] = [BOLD, ITALIC, UNDER, STRIKE, HIGHLIGHT, CODE];

/// The ways a style is written: `(opening, closing)`, the first is the one applied.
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

/// The inline styles of `line` (see `inline`), one word per byte.
pub fn flags(line: &str, from: usize) -> Vec<u16> {
    let mut flags = vec![0u16; line.len()];
    inline(line, from.min(line.len()), &mut flags);
    flags
}

/// The span of style `flag` that holds `sel` (bytes of `line`, `flags` taken from `flags`): the
/// ranges of its opening and closing marks, enough to remove it. `None` if `sel` is not
/// entirely inside such a span. A lone cursor counts when it touches the span, or
/// when it is between the opening and closing marks.
// ponytail: removes the whole span, without splitting it around a smaller selection;
// a selection straddling two spans of the same style removes neither (the style is applied again).
pub fn unmark(line: &str, flags: &[u16], sel: Range<usize>, flag: u16) -> Option<(Range<usize>, Range<usize>)> {
    let has = |i: usize| flags.get(i).is_some_and(|f| f & flag != 0);
    let pivot = if sel.is_empty() {
        let at = sel.start;
        let touching = [Some(at), at.checked_sub(1)].into_iter().flatten().find(|&i| has(i) && flags[i] & DIM == 0);
        match touching {
            Some(i) => i,
            None => {
                // `**|**`: an empty span, the cursor between its marks.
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
    // A color highlight is written `<mark class="…">…</mark>`.
    if flag == HIGHLIGHT
        && let Some(m) = line[..s].rfind("<mark")
        && mark_tag(&line[m..], false) == Some(s - m)
    {
        signs.push((line[m..s].to_string(), "</mark>"));
    }
    signs.iter().find_map(|(open, close)| {
        // The closing mark carries the style of the bytes it closes: it is in the span, or just after.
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

/// Colors a line of code: comments, strings, numbers and keywords.
// ponytail: a single line-by-line lexer for all languages, with no state from one
// line to the next (`/* */` comments and multi-line strings ignored).
// Move to a grammar per language (tree-sitter) if coloring becomes wrong.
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
                // In Rust, `'a` is a lifetime: only `'x'` or `'\n'` is a character.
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

/// Content (fences excluded) of the code block that contains byte `at`. A
/// ``` without a closing fence opens no block.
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

/// Symbols to display in place of their ASCII spelling (`->` becomes `→`), outside
/// code and links: (start byte, replaced length, symbol). The text does not change.
pub fn symbols(line: &str, from: usize, flags: &[u16]) -> Vec<(usize, usize, &'static str)> {
    let b = line.as_bytes();
    // A symbol stuck to another operator (`-->`, `!==`, `<--`) stays as is.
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

/// First image of the line, `![alt](path)` or `![[path]]`.
pub fn image(line: &str) -> Option<Image> {
    images(line).into_iter().next()
}

/// First formula of the line, `$$…$$` or `$…$`: its range, its source, and
/// whether it is display math (`$$`).
pub fn math(line: &str) -> Option<(Range<usize>, &str, bool)> {
    let mut from = 0;
    while let Some(i) = line[from..].find('$') {
        let start = from + i;
        let n = if line[start..].starts_with("$$") { 2 } else { 1 };
        let body = &line[start + n..];
        if let Some(len) = body.find(&"$$"[..n])
            && len > 0
            // Like pandoc: a `$` stuck to the formula, and not followed by a digit,
            // to leave "5 $ et 10 $" or "$5 et $10" alone.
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

/// Tags and links (lowercase) of a whole note, outside code, comments and formulas, deduplicated: a wikilink by its
/// whole target, a Markdown link or picture by the name of its file.
pub fn index(text: &str) -> (Vec<String>, Vec<String>) {
    let reading = read(text);
    // Front matter tags (`tags: [a, b]`) count as the text's, with or without `#`. A tag is one whatever its case.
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

// ----- Callouts and tables -----

/// How a callout stands when the note is opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fold {
    /// No mark: it does not fold.
    Fixed,
    /// `[!note]+`
    Open,
    /// `[!note]-`
    Closed,
}

/// The first line of a callout, `> [!type]- Title`, by the bytes of its parts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Callout {
    /// `[!type]`, its brackets included.
    pub label: Range<usize>,
    /// The type, without what may follow it after a `|`.
    pub kind: Range<usize>,
    pub fold: Fold,
    /// What is after the marks; empty when the type is the title.
    pub title: Range<usize>,
}

/// The callout that a quote line opens.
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

/// Kind of callout opened by a `> [!NOTE]` quote (GitHub syntax).
pub fn callout(line: &str) -> Option<Range<usize>> {
    callout_parts(line).map(|callout| callout.label)
}

// ----- Gestures on a table: pure functions on the `table` grid (the header, the dash line, the
// body). A "visible" rank does not count the dash line: 0 is the header, 1 the first body row.
// Each gesture returns the changed grid, always rectangular and with its dashes; `None` when nothing is left.

/// Headings of the text: level (1 to 6), label, start of their line. A code block line
/// is not a heading, nor is a front matter line; as on screen, a ``` without a
/// closing fence opens no block.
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

/// Comments of the line, written in CriticMarkup `{==text==}{>>comment<<}`: the range
/// of the whole, that of the commented text and that of the comment. A comment on its own,
/// `{>>comment<<}`, has an empty commented text, at its start.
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

/// The comment `said` on `passage`, as `comments` reads it back: `{==passage==}{>>said<<}`.
pub fn comment_on(passage: &str, said: &str) -> String {
    format!("{{=={passage}==}}{{>>{said}<<}}")
}

/// A comment of the note, as its panel lists it.
#[derive(Debug, PartialEq)]
pub struct Note<'a> {
    /// The commented text; empty for a comment on its own.
    pub noted: &'a str,
    /// What is said, without the name of the row or column it starts with, if any.
    pub said: &'a str,
    /// The byte where the whole starts, and the one where the comment starts.
    pub at: usize,
    pub inside: usize,
    /// The byte where the whole ends.
    pub end: usize,
    /// What it is on, in a table; `None` elsewhere.
    pub scope: Option<Scope>,
}

/// Name of column `c` as a spreadsheet writes it: `A`, `B`… `Z`, `AA`.
pub fn column_letters(c: usize) -> String {
    let (mut n, mut name) = (c + 1, String::new());
    while n > 0 {
        name.insert(0, (b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    name
}

/// All the note's comments, outside code blocks.
pub fn all_comments(text: &str) -> Vec<Note<'_>> {
    // Almost no note has any: a single search says so, without reading the lines.
    if !text.contains("{==") && !text.contains("{>>") {
        return Vec::new();
    }
    let (mut found, mut row) = (Vec::new(), None::<usize>);
    // `row`: line of the table we are in (the header is 0, the dashes 1).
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
