mod tags;

use tags::{Tag, next_tag, raw_end};

const MAX_PAGE: usize = 8 << 20;
const MAX_WORK: usize = 6_000_000;
const TAG_WEIGHT: usize = 8;
const FORMATTING_WEIGHT: usize = 20;

const VOID: &str =
    "area base basefont bgsound br col embed frame hr image img input keygen link meta param source track wbr";
const SELF_CLOSING: &str = "p li dd dt option tr td th thead tbody tfoot colgroup caption html head body";
const FORMATTING: &str = "a b big code em font i nobr s small strike strong tt u";
const RAW: &str = "script style textarea title xmp iframe noembed noframes noscript plaintext";
const FOREIGN: &str = "svg math";
const HTML_AGAIN: &str = "foreignobject desc title mi mo mn ms mtext annotation-xml";
const BREAKOUT: &str = "b big blockquote body br center code dd div dl dt em embed h1 h2 h3 h4 h5 h6 head hr i img li \
    listing menu meta nobr ol p pre ruby s small span strong strike sub sup table tt u ul var font";

fn is(name: &str, list: &str) -> bool {
    list.split_ascii_whitespace().any(|n| n == name)
}

#[derive(Default)]
struct Open {
    names: Vec<String>,
    formatting: usize,
}

impl Open {
    fn drawing(&self) -> Option<usize> {
        let context = self.names.iter().rposition(|n| is(n, FOREIGN) || is(n, HTML_AGAIN))?;
        is(&self.names[context], FOREIGN).then_some(context)
    }

    fn leave_drawings(&mut self) {
        while let Some(at) = self.drawing() {
            self.names.truncate(at);
        }
    }

    fn close(&mut self, name: &str) {
        if self.names.last().is_some_and(|last| last == name) {
            self.names.pop();
            self.formatting -= usize::from(is(name, FORMATTING));
        }
    }

    fn work(&self, tag: &Tag) -> usize {
        TAG_WEIGHT + tag.attributes * tag.attributes / 8 + self.names.len() + self.formatting * FORMATTING_WEIGHT
    }

    fn is_obscure(&self, name: &str) -> bool {
        let inside = |list| self.names.iter().any(|n| is(n, list));
        let innermost = self.names.iter().rev().find(|n| is(n, "table template"));
        let raw = is(name, RAW) && (inside(FOREIGN) || inside("select") && !is(name, "script style"));
        raw || name == "frameset" || name == "col" && innermost.is_some_and(|n| n == "template")
    }
}

pub fn start(s: &str, max: usize) -> &str {
    let end = (0..=max.min(s.len())).rev().find(|at| s.is_char_boundary(*at));
    &s[..end.unwrap_or(0)]
}

pub fn affordable(source: &str) -> &str {
    let source = start(source, MAX_PAGE);
    let mut open = Open::default();
    let (mut work, mut at) = (0, 0);
    while let Some(tag) = next_tag(source, at) {
        let name = tag.name.as_str();
        at = tag.end;
        work += open.work(&tag);
        if work > MAX_WORK {
            return &source[..tag.start];
        }
        if is(name, if tag.closes { "p br" } else { BREAKOUT }) {
            open.leave_drawings();
        }
        if tag.closes {
            open.close(name);
            continue;
        }
        let in_drawing = open.drawing().is_some();
        if !in_drawing && open.is_obscure(name) {
            return &source[..tag.start];
        }
        if in_drawing {
            if tag.closed {
                continue;
            }
        } else if is(name, RAW) {
            at = raw_end(source, at, name);
            continue;
        } else if is(name, VOID) || is(name, SELF_CLOSING) {
            continue;
        }
        open.formatting += usize::from(is(name, FORMATTING));
        open.names.push(tag.name);
    }
    source
}
