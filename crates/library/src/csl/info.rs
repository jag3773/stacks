//! What a CSL file says about itself, read without its style being usable.

use logic::lang::tr;

use super::CslError;
use crate::js::{re, trim};

/// A style's title, class ("in-text" or "note") and default language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyleInfo {
    pub title: Option<String>,
    pub class: Option<String>,
    pub default_locale: Option<String>,
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut all = re!(r#"\s([\w:-]+)\s*=\s*["']([^"']*)["']"#).captures_iter(tag);
    all.find(|m| &m[1] == name).map(|m| m[2].to_string())
}

pub fn style_info(xml: &str) -> Result<StyleInfo, CslError> {
    let Some(tag) = re!(r"<style\b[^>]*>").find(xml) else {
        let why = tr("it has no <style> element", "il n'a pas d'élément <style>");
        return Err(CslError::NotAStyle(why.to_string()));
    };
    let title = re!(r"<info>[\s\S]*?<title>([^<]*)</title>").captures(xml).map(|m| trim(&m[1]).to_string());
    Ok(StyleInfo {
        title,
        class: attribute(tag.as_str(), "class"),
        default_locale: attribute(tag.as_str(), "default-locale"),
    })
}

/// The language of a locale file, from its `xml:lang`: "de-DE".
pub fn locale_lang(xml: &str) -> Option<String> {
    attribute(re!(r"<locale\b[^>]*>").find(xml)?.as_str(), "xml:lang")
}
