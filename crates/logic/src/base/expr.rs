use super::{
    BaseFilter,
    lex::{Kind, Tokens, tokens},
};
use crate::path::VaultPath;

const DEEPEST: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    InFolder(VaultPath),
    HasTag(Vec<String>),
    HasProperty(String),
    Compare { left: Operand, cmp: Cmp, right: Literal },
    Contains { property: String, value: Literal },
    IsEmpty(String),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    Extension,
    Property(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Text(String),
    Number(f64),
    Bool(bool),
    Date(Moment),
}

pub type Moment = [u32; 6];

pub fn compile(filter: &BaseFilter) -> Expr {
    let all = |list: &[BaseFilter]| list.iter().map(compile).collect::<Vec<_>>();
    match filter {
        BaseFilter::Expr(text) => parse_expr(text),
        BaseFilter::Or(list) | BaseFilter::Not(list) if list.is_empty() => Expr::And(Vec::new()),
        BaseFilter::And(list) => Expr::And(all(list)),
        BaseFilter::Or(list) => Expr::Or(all(list)),
        BaseFilter::Not(list) => Expr::Not(Box::new(Expr::Or(all(list)))),
    }
}

pub fn unsupported(filter: &BaseFilter) -> Vec<String> {
    fn collect(expr: Expr, out: &mut Vec<String>) {
        match expr {
            Expr::Unsupported(text) if !text.is_empty() && !out.contains(&text) => out.push(text),
            Expr::Not(inner) => collect(*inner, out),
            Expr::And(list) | Expr::Or(list) => list.into_iter().for_each(|e| collect(e, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    collect(compile(filter), &mut out);
    out
}

pub fn parse_expr(text: &str) -> Expr {
    let tokens = tokens(text);
    let read = if tokens.whole { Reader { text, tokens: &tokens }.any(0..tokens.kinds.len(), 0) } else { None };
    read.unwrap_or_else(|| Expr::Unsupported(text.trim().to_string()))
}

type Span = std::ops::Range<usize>;

struct Reader<'a> {
    text: &'a str,
    tokens: &'a Tokens,
}

impl Reader<'_> {
    fn any(&self, span: Span, depth: usize) -> Option<Expr> {
        let mut parts =
            self.split(span, &Kind::Or).into_iter().map(|s| self.all(s, depth)).collect::<Option<Vec<_>>>()?;
        if parts.len() == 1 { parts.pop() } else { Some(Expr::Or(parts)) }
    }

    fn all(&self, span: Span, depth: usize) -> Option<Expr> {
        let mut parts =
            self.split(span, &Kind::And).into_iter().map(|s| self.one(s, depth)).collect::<Option<Vec<_>>>()?;
        if parts.len() == 1 { parts.pop() } else { Some(Expr::And(parts)) }
    }

    fn one(&self, span: Span, depth: usize) -> Option<Expr> {
        let kinds = self.tokens.kinds.get(span.clone()).filter(|kinds| !kinds.is_empty())?;
        let known = match kinds {
            _ if depth >= DEEPEST => None,
            [Kind::Not, ..] if !self.compares(span.clone()) => {
                Some(Expr::Not(Box::new(self.one(span.start + 1..span.end, depth + 1)?)))
            }
            [Kind::Open('('), .., Kind::Close(')')] if self.closes(span.clone()) => {
                Some(self.any(span.start + 1..span.end - 1, depth + 1)?)
            }
            _ => call(kinds).or_else(|| comparison(kinds)),
        };
        Some(known.unwrap_or_else(|| {
            let (first, last) = (&self.tokens.at[span.start], &self.tokens.at[span.end - 1]);
            Expr::Unsupported(self.text[first.start..last.end].to_string())
        }))
    }

    fn split(&self, span: Span, sign: &Kind) -> Vec<Span> {
        let mut parts = Vec::new();
        let mut start = span.start;
        for at in self.outside(span.clone()).filter(|&i| self.tokens.kinds[i] == *sign) {
            parts.push(start..at);
            start = at + 1;
        }
        parts.push(start..span.end);
        parts
    }

    fn compares(&self, span: Span) -> bool {
        self.outside(span).any(|i| matches!(self.tokens.kinds[i], Kind::Cmp(_)))
    }

    fn closes(&self, span: Span) -> bool {
        self.outside(span.clone()).eq([span.end - 1])
    }

    fn outside(&self, span: Span) -> impl Iterator<Item = usize> {
        let mut depth = 0usize;
        span.filter(move |&i| {
            match self.tokens.kinds[i] {
                Kind::Open(_) => depth += 1,
                Kind::Close(_) => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0
        })
    }
}

fn is(kind: &Kind, name: &str) -> bool {
    matches!(kind, Kind::Word(w) if w == name)
}

pub(super) fn property(kinds: &[Kind]) -> Option<String> {
    let plain = |w: &str| !w.contains('-') && !matches!(w, "file" | "formula" | "note" | "this" | "true" | "false");
    match kinds {
        [Kind::Word(name)] if plain(name) => Some(name.clone()),
        [note, Kind::Dot, Kind::Word(name)] if is(note, "note") && !name.contains('-') => Some(name.clone()),
        [note, Kind::Open('['), Kind::Str(name), Kind::Close(']')] if is(note, "note") => Some(name.clone()),
        _ => None,
    }
}

fn call(kinds: &[Kind]) -> Option<Expr> {
    let open = kinds.iter().rposition(|k| *k == Kind::Open('('))?;
    let ([target @ .., Kind::Dot, Kind::Word(name)], [_, args @ .., Kind::Close(')')]) = kinds.split_at(open) else {
        return None;
    };
    if let [file] = target
        && is(file, "file")
    {
        return match (name.as_str(), texts(args)?.as_slice()) {
            ("inFolder", [folder]) => VaultPath::new(folder.trim_start_matches(['/', '\\'])).ok().map(Expr::InFolder),
            ("hasProperty", [property]) => Some(Expr::HasProperty(property.clone())),
            ("hasTag", tags) => Some(Expr::HasTag(tags.to_vec())),
            _ => None,
        };
    }
    let property = property(target)?;
    match name.as_str() {
        "contains" => Some(Expr::Contains { property, value: literal(args)? }),
        "isEmpty" if args.is_empty() => Some(Expr::IsEmpty(property)),
        _ => None,
    }
}

fn texts(args: &[Kind]) -> Option<Vec<String>> {
    args.split(|k| *k == Kind::Comma)
        .map(|arg| match arg {
            [Kind::Str(s)] => Some(s.clone()),
            _ => None,
        })
        .collect()
}

fn comparison(kinds: &[Kind]) -> Option<Expr> {
    let at = kinds.iter().position(|k| matches!(k, Kind::Cmp(_)))?;
    let Kind::Cmp(cmp) = kinds[at] else { return None };
    let ordered = !matches!(cmp, Cmp::Eq | Cmp::Ne);
    let right = match literal(&kinds[at + 1..])? {
        Literal::Text(text) if ordered => Literal::Date(moment(&text).filter(|_| text.contains('-'))?),
        Literal::Bool(_) if ordered => return None,
        right => right,
    };
    let left = match &kinds[..at] {
        [file, Kind::Dot, ext] if is(file, "file") && is(ext, "ext") => {
            matches!(right, Literal::Text(_)).then_some(Operand::Extension)?
        }
        left => Operand::Property(property(left)?),
    };
    Some(Expr::Compare { left, cmp, right })
}

fn literal(kinds: &[Kind]) -> Option<Literal> {
    match kinds {
        [Kind::Str(s)] => Some(Literal::Text(s.clone())),
        [Kind::Num(n)] => Some(Literal::Number(*n)),
        [word] if is(word, "true") || is(word, "false") => Some(Literal::Bool(is(word, "true"))),
        [date, Kind::Open('('), Kind::Str(s), Kind::Close(')')] if is(date, "date") => moment(s).map(Literal::Date),
        _ => None,
    }
}

pub(super) fn moment(text: &str) -> Option<Moment> {
    let number =
        |s: &str, len: usize| (s.len() == len && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?;
    let (day, time) = match text.trim().split_once(['T', ' ']) {
        Some((day, time)) => (day, Some(time)),
        None => (text.trim(), None),
    };
    let mut out = [0, 1, 1, 0, 0, 0];
    let day: Vec<&str> = day.split('-').collect();
    let time: Vec<&str> = time.map(|t| t.split(':').collect()).unwrap_or_default();
    if day.len() > 3 || !matches!((day.len(), time.len()), (_, 0) | (3, 2 | 3)) {
        return None;
    }
    for (i, part) in day.into_iter().enumerate() {
        out[i] = number(part, if i == 0 { 4 } else { 2 })?;
    }
    for (i, part) in time.into_iter().enumerate() {
        out[3 + i] = number(part, 2)?;
    }
    let [_, month, day, hour, minute, second] = out;
    let real = (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60 && second < 60;
    real.then_some(out)
}
