//! Annotations as Markdown callouts, page by page. What is written here goes into files the plugin also
//! writes, so it is in English in every language.

use super::{Annotation, AnnotationKind, ColorMap, rule_for};
use crate::{
    js::{is_space, trim},
    template::escape_markdown,
};

pub struct RenderOptions<'a> {
    /// What a link calls the PDF, such as "smith2020.pdf".
    pub linktext: &'a str,
    pub colors: &'a ColorMap,
    /// The level of the headings of pages: one below the annotations heading.
    pub page_heading_level: usize,
}

/// The section's text, without its markers. Empty when there is no annotation.
pub fn render_annotations(list: &[Annotation], o: &RenderOptions) -> String {
    // These would close the link, or start its alias.
    let link = o.linktext.replace(['[', ']', '|', '#', '^'], " ");
    let hashes = "#".repeat(o.page_heading_level.clamp(1, 6));
    let mut out: Vec<String> = Vec::new();
    let mut page = None;
    for a in list {
        let label = escape_markdown(&a.page_label);
        if page != Some(a.page) {
            page = Some(a.page);
            out.extend([format!("{hashes} Page {label}"), String::new()]);
        }
        let rule = rule_for(a, o.colors);
        let title = escape_markdown(&rule.label);
        out.push(format!("> [!{}] {title} · [[{link}#page={}|p. {label}]]", rule.callout, a.page));
        if !a.text.is_empty() {
            quote(&mut out, &a.text, ">");
        } else if a.kind != AnnotationKind::Note {
            out.push(format!("> ![[{link}#page={}]]", a.page));
        }
        if a.kind == AnnotationKind::Note {
            a.comments.iter().for_each(|c| quote(&mut out, c, ">"));
        } else {
            for (i, comment) in a.comments.iter().enumerate() {
                match i {
                    0 => out.extend([">".to_string(), "> > [!note] Comment".to_string()]),
                    _ => out.push("> >".to_string()),
                }
                quote(&mut out, comment, "> >");
            }
        }
        // The block ID of a callout stands on its own line, after an empty one.
        out.extend([String::new(), format!("^ann-{}", a.id), String::new()]);
    }
    out.join("\n").trim_end_matches(is_space).to_string()
}

/// Text from the PDF as lines of a callout, escaped, its line ends kept.
fn quote(out: &mut Vec<String>, text: &str, prefix: &str) {
    out.extend(text.split('\n').map(trim).map(|line| match line {
        "" => prefix.to_string(),
        line => format!("{prefix} {}", escape_markdown(line)),
    }));
}
