//! What tags become: tags of the vault, or properties by the user's rules.

use logic::{front::PropertyValue, lang::tr};

use crate::{
    importers::record::fill,
    js::{re, trim},
};

/// Tags that set a property: "Own = owned: true". A rule on the status decides it; when several apply,
/// the first wins.
#[derive(Clone, Debug, PartialEq)]
pub struct TagRule {
    /// In lower case. A `*` at the end stands for anything: "reviewed-in-*".
    pub tag: String,
    pub property: String,
    pub value: PropertyValue,
}

/// The rules of a text, one on each line, and the lines that are not one, told for the user. `true`,
/// `false` and numbers are values of their type. Lines that start with `#` are comments.
pub fn parse_tag_rules(text: &str) -> (Vec<TagRule>, Vec<String>) {
    let (mut rules, mut errors) = (Vec::<TagRule>::new(), Vec::new());
    for line in text.split('\n').map(trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let parts = re!(r"^(.+?)\s*=\s*([^:]+):\s*(.*)$").captures(line);
        let Some((tag, property, value)) = parts
            .as_ref()
            .map(|m| (trim(&m[1]).to_lowercase(), trim(&m[2]).to_string(), trim(&m[3]).to_string()))
            .filter(|(tag, property, _)| !tag.is_empty() && !property.is_empty())
        else {
            errors.push(fill(
                tr("\"{}\" isn't \"tag = property: value\"", "« {} » n'est pas « étiquette = propriété : valeur »"),
                &[line],
            ));
            continue;
        };
        let value = match value.as_str() {
            "true" => PropertyValue::Bool(true),
            "false" => PropertyValue::Bool(false),
            number if re!(r"^-?\d+(\.\d+)?$").is_match(number) => {
                number.parse().map_or_else(|_| value.clone().into(), PropertyValue::Number)
            }
            _ => value.into(),
        };
        let rule = TagRule { tag, property, value };
        // A tag written twice keeps its place and takes its last rule.
        match rules.iter_mut().find(|r| r.tag == rule.tag) {
            Some(old) => *old = rule,
            None => rules.push(rule),
        }
    }
    (rules, errors)
}

/// A tag as Obsidian takes it: hyphens for spaces, and no punctuation that would end it.
pub fn tag_text(tag: &str) -> String {
    let tag = trim(tag);
    let joined = re!(r"\s+").replace_all(tag.strip_prefix('#').unwrap_or(tag), "-");
    // Marks are part of letters in many scripts: without them, "हिन्दी" is another word.
    re!(r"[^\p{L}\p{M}\p{N}_\-/]").replace_all(&joined, "").into_owned()
}

/// The rule of a tag and its place. A tag is compared as written and as the vault keeps it: "Reviewed in
/// 2025" is #Reviewed-in-2025.
pub(super) fn rule_of<'a>(rules: &'a [TagRule], tag: &str) -> Option<(usize, &'a TagRule)> {
    let applies = |rule: &TagRule, tag: &str| match rule.tag.strip_suffix('*') {
        Some(start) => tag.starts_with(start),
        None => tag == rule.tag,
    };
    [trim(tag).to_lowercase(), tag_text(tag).to_lowercase()]
        .iter()
        .find_map(|tag| rules.iter().enumerate().find(|(_, rule)| applies(rule, tag)))
}
