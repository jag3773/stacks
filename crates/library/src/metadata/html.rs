mod limit;

pub use limit::start;
use scraper::{ElementRef, Html, Node, Selector};

use crate::js::{collapse_space, is_space, re, trim};

const MAX_TEXT: usize = 200_000;

macro_rules! sel {
    ($selector:expr) => {{
        static SELECTOR: std::sync::LazyLock<scraper::Selector> =
            std::sync::LazyLock::new(|| scraper::Selector::parse($selector).unwrap_or_else(|e| panic!("{e}")));
        &*SELECTOR
    }};
}
pub(crate) use sel;

pub struct Page {
    html: Html,
    has_template: bool,
}

impl Page {
    pub fn parse(source: &str) -> Page {
        let html = Html::parse_document(limit::affordable(source));
        let has_template = html.select(sel!("template")).next().is_some();
        Page { html, has_template }
    }

    pub fn all<'a>(&'a self, selector: &'a Selector) -> impl Iterator<Item = ElementRef<'a>> {
        let in_template = |el: &ElementRef| el.ancestors().any(|n| is_named(n.value(), "template"));
        self.html.select(selector).filter(move |el| !self.has_template || !in_template(el))
    }

    pub fn first<'a>(&'a self, selector: &'a Selector) -> Option<ElementRef<'a>> {
        self.all(selector).next()
    }

    pub fn line(&self, selector: &Selector) -> Option<String> {
        line(self.first(selector)?)
    }
}

fn is_named(node: &Node, name: &str) -> bool {
    node.as_element().is_some_and(|e| e.name() == name)
}

pub fn line(el: ElementRef) -> Option<String> {
    Some(one_line(&element_text(el))).filter(|t| !t.is_empty())
}

pub fn one_line(s: &str) -> String {
    collapse_space(&s.replace(['\u{200e}', '\u{200f}'], " "))
}

enum Step<'a> {
    Text(&'a str),
    Open(&'a str),
    Close(&'a str),
}

fn walk<'a>(root: ElementRef<'a>, skipped: &[&str], mut visit: impl FnMut(Step<'a>)) {
    let mut next = root.first_child();
    while let Some(node) = next {
        next = match node.value() {
            Node::Text(text) => {
                visit(Step::Text(text));
                None
            }
            Node::Element(e) if !skipped.contains(&e.name()) => {
                visit(Step::Open(e.name()));
                if !node.has_children() {
                    visit(Step::Close(e.name()));
                }
                node.first_child()
            }
            _ => None,
        };
        let mut left = node;
        while next.is_none() {
            next = left.next_sibling();
            if next.is_none() {
                match left.parent() {
                    Some(parent) if parent != *root => left = parent,
                    _ => return,
                }
                if let Node::Element(e) = left.value() {
                    visit(Step::Close(e.name()));
                }
            }
        }
    }
}

pub fn element_text(el: ElementRef) -> String {
    let mut out = String::new();
    walk(el, &["noscript", "template"], |step| {
        if let Step::Text(text) = step
            && out.len() < MAX_TEXT
        {
            out.push_str(text);
        }
    });
    out
}

pub fn script_text(el: ElementRef) -> String {
    el.text().collect()
}

const BLOCKS: [&str; 16] = [
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "section",
    "article",
    "tr",
    "table",
];

pub fn block_text(el: ElementRef) -> Option<String> {
    let mut out = String::new();
    walk(el, &["script", "style", "noscript", "template"], |step| match step {
        Step::Text(text) => push_collapsed(&mut out, text),
        Step::Open("br") => out.push('\n'),
        Step::Open(name) | Step::Close(name) if BLOCKS.contains(&name) => out.push_str("\n\n"),
        _ => {}
    });
    tidy(&out)
}

fn push_collapsed(out: &mut String, s: &str) {
    let mut after_space = false;
    for c in s.chars() {
        let space = is_space(c);
        if !space || !after_space {
            out.push(if space { ' ' } else { c });
        }
        after_space = space;
    }
}

pub fn tidy(s: &str) -> Option<String> {
    let s = s.replace(['\u{200e}', '\u{200f}', '\u{a0}'], " ");
    let lines: Vec<_> = s.split('\n').map(|line| re!(r"[ \t\r\f\v]+").replace_all(line, " ")).collect();
    let text = lines.iter().map(|line| trim(line)).collect::<Vec<_>>().join("\n");
    let text = re!(r"\n{3,}").replace_all(&text, "\n\n");
    Some(trim(&text)).filter(|t| !t.is_empty()).map(String::from)
}

pub fn html_to_text(html: &str) -> Option<String> {
    let page = Page::parse(&format!("<!doctype html><html><head></head><body>{html}</body></html>"));
    block_text(page.first(sel!("body"))?)
}
