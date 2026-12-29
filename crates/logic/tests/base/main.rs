//! `.base` files: reading them, what they say about a library, their filters, and the one Stacks writes.

mod filters;
mod names;
mod parsing;
mod starter;

/// The base the plugin's own guide shows.
const GUIDE_BASE: &str = r#"
filters:
  and:
    - file.inFolder("References")
    - file.hasProperty("citekey")
formulas:
  name: file.asLink(title)
  pdf_icon: 'if(pdf, link(pdf.toString()), "")'
properties:
  formula.name:
    displayName: Title
views:
  - type: table
    name: Library
    groupBy:
      property: status
      direction: ASC
    order: [formula.name, authors, year, type, formula.pdf_icon]
  - type: table
    name: Queue
    filters: 'status == "queued"'
    order: [formula.name, authors, year, added]
"#;
