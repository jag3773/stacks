//! A style or a locale as the tree citeproc-js works on. The script can read XML itself, but takes seconds
//! over a long style; it accepts this instead.

use std::collections::HashMap;

use logic::lang::tr;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::js::re;

/// The Chicago style, among the longest, goes 35 levels deep.
const DEEPEST: usize = 100;
/// Elements once every macro is written out: 156,000 for the Chicago style.
const LONGEST: usize = 5_000_000;

#[derive(Debug, PartialEq, Serialize)]
pub struct Element {
    name: String,
    /// In the order of the file, which is that of the script's work.
    attrs: Map<String, Value>,
    children: Vec<Node>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(untagged)]
enum Node {
    Element(Element),
    Text(String),
}

fn too_deep() -> String {
    tr("its parts are nested too deeply", "ses éléments sont trop imbriqués").to_string()
}

/// How deep the tags of an XML text go, before a parser follows them.
fn is_too_deep(xml: &str) -> bool {
    let mut depth = 0usize;
    re!(r#"<(/?)[A-Za-z](?:[^<>"']|"[^"]*"|'[^']*')*>"#).captures_iter(xml).any(|tag| {
        match (&tag[1], tag[0].ends_with("/>")) {
            ("/", _) => depth = depth.saturating_sub(1),
            (_, false) => depth += 1,
            _ => {}
        }
        depth > DEEPEST
    })
}

/// The tree of an XML text, or why it has none.
pub fn tree(xml: &str) -> Result<Element, String> {
    if is_too_deep(xml) {
        return Err(too_deep());
    }
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let document = roxmltree::Document::parse_with_options(xml, options).map_err(|e| e.to_string())?;
    let root = element(document.root_element());
    if ends(&root) { Ok(root) } else { Err(too_deep()) }
}

fn element(node: roxmltree::Node) -> Element {
    let name = node.tag_name().name().to_string();
    let attribute = |a: roxmltree::Attribute| {
        let prefix = if a.namespace() == Some(roxmltree::NS_XML_URI) { "xml:" } else { "" };
        (format!("{prefix}{}", a.name()), Value::from(a.value()))
    };
    let mut children: Vec<Node> =
        node.children().filter(|n| n.is_element()).map(|n| Node::Element(element(n))).collect();
    // Only an element without others inside has a text; a term keeps an empty one, which says to write nothing.
    if children.is_empty() {
        let text: String = node.children().filter(|n| n.is_text()).filter_map(|n| n.text()).collect();
        if !text.is_empty() || matches!(name.as_str(), "term" | "single" | "multiple") {
            children.push(Node::Text(text.replace("\r\n", " ").replace(['\n', '\r'], " ")));
        }
    }
    Element { name, attrs: node.attributes().map(attribute).collect(), children }
}

impl Element {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attrs.get(name)?.as_str()
    }

    fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    /// The address of the style this one only points to.
    pub fn parent(&self) -> Option<&str> {
        let links = self.elements().filter(|e| e.name == "info").flat_map(Element::elements);
        let mut links = links.filter(|e| e.name == "link");
        let parent = links.find(|e| e.attribute("rel") == Some("independent-parent"))?;
        parent.attribute("href")
    }

    pub fn has(&self, name: &str) -> bool {
        self.elements().any(|e| e.name == name)
    }
}

/// A part of a style: how deep it goes, how many elements it has, and the macros it calls at each depth.
#[derive(Default)]
struct Part<'a> {
    depth: usize,
    size: usize,
    calls: Vec<(usize, &'a str)>,
}

fn measure<'a>(e: &'a Element, depth: usize, out: &mut Part<'a>) {
    out.depth = out.depth.max(depth);
    out.size += 1;
    out.calls.extend(e.attribute("macro").map(|name| (depth, name)));
    e.elements().for_each(|child| measure(child, depth + 1, out));
}

/// Whether every macro ends before it gets too deep or too long. The script writes them all out, one inside
/// the other, and one that calls itself would take all the memory.
fn ends(style: &Element) -> bool {
    let mut parts: HashMap<&str, Part> = HashMap::new();
    for e in style.elements() {
        let name = e.attribute("name").filter(|_| e.name == "macro").unwrap_or_default();
        measure(e, 1, parts.entry(name).or_default());
    }
    let mut known = HashMap::new();
    parts.keys().all(|name| whole(name, &parts, &mut known, 0).is_some_and(|(_, size)| size <= LONGEST))
}

/// The depth and the size of a macro with those it calls, `None` when it does not end.
fn whole<'a>(
    name: &'a str,
    parts: &HashMap<&'a str, Part<'a>>,
    known: &mut HashMap<&'a str, (usize, usize)>,
    level: usize,
) -> Option<(usize, usize)> {
    if let Some(found) = known.get(name) {
        return Some(*found);
    }
    let Some(part) = parts.get(name) else { return Some((0, 0)) };
    if level > DEEPEST {
        return None;
    }
    let (mut depth, mut size) = (part.depth, part.size);
    for (at, called) in &part.calls {
        let (more, elements) = whole(called, parts, known, level + 1)?;
        depth = depth.max(at + more);
        size = size.saturating_add(elements);
    }
    known.insert(name, (depth, size));
    (depth <= DEEPEST).then_some((depth, size))
}
