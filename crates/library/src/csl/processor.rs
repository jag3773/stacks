use serde::{Deserialize, Serialize};

use super::{
    BUNDLED_LOCALE, BUNDLED_STYLE, Cite, CslError, Formatted,
    engine::Engine,
    info::{StyleInfo, locale_lang, style_info},
    locator::split_locator,
    tree::{Element, tree},
};
use crate::citation::CslItem;

pub struct CslProcessor {
    engine: Engine,
    info: StyleInfo,
}

#[derive(Serialize)]
struct Load {
    style: Element,
    locales: Vec<Locale>,
    lang: String,
    force: bool,
}

#[derive(Serialize)]
struct Locale {
    lang: String,
    tree: Element,
}

#[derive(Serialize)]
struct Bibliography<'a> {
    items: &'a [CslItem],
}

#[derive(Serialize)]
struct Citation<'a> {
    items: &'a [CslItem],
    cites: Vec<CiteItem<'a>>,
    in_text: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct CiteItem<'a> {
    id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prefix: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    suffix: Option<&'a str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    suppress_author: bool,
}

impl<'a> CiteItem<'a> {
    fn new(cite: &'a Cite) -> CiteItem<'a> {
        let place = cite.locator.as_deref().and_then(split_locator);
        let (label, locator) = place.map_or((None, None), |(label, text)| (Some(label.csl()), Some(text)));
        let text = |text: &'a Option<String>| text.as_deref().filter(|text| !text.is_empty());
        CiteItem {
            id: &cite.id,
            label,
            locator,
            prefix: text(&cite.prefix),
            suffix: text(&cite.suffix),
            suppress_author: cite.suppress_author,
        }
    }
}

fn trimmed(xml: &str) -> &str {
    xml.trim_start_matches(crate::js::is_space)
}

impl CslProcessor {
    pub fn bundled() -> Result<CslProcessor, CslError> {
        CslProcessor::new(BUNDLED_STYLE, &[], None)
    }

    pub fn new(style: &str, locales: &[&str], lang: Option<&str>) -> Result<CslProcessor, CslError> {
        let style = trimmed(style);
        let info = style_info(style)?;
        let style = tree(style).map_err(CslError::NotAStyle)?;
        if let Some(parent) = style.parent().filter(|_| !style.has("citation")) {
            return Err(CslError::Dependent(parent.to_string()));
        }
        let read = |xml: &str| {
            let xml = trimmed(xml);
            let lang = locale_lang(xml).ok_or_else(|| CslError::NotALocale(super::no_lang()))?;
            Ok(Locale { lang, tree: tree(xml).map_err(CslError::NotALocale)? })
        };
        let mut known = vec![read(BUNDLED_LOCALE)?];
        for xml in locales {
            known.push(read(xml)?);
        }
        let asked = lang.map(str::to_string).or_else(|| known.get(1).map(|locale| locale.lang.clone()));
        let force = asked.is_some();
        let lang = asked.or_else(|| info.default_locale.clone()).unwrap_or_else(|| "en-US".to_string());
        let engine = Engine::start().map_err(CslError::Engine)?;
        engine.call("load", json(&Load { style, locales: known, lang, force })?).map_err(CslError::NotAStyle)?;
        Ok(CslProcessor { engine, info })
    }

    pub fn title(&self) -> Option<&str> {
        self.info.title.as_deref()
    }

    pub fn is_note(&self) -> bool {
        self.info.class.as_deref() == Some("note")
    }

    pub fn bibliography(&self, items: &[CslItem]) -> Result<Formatted, CslError> {
        self.format("bibliography", &Bibliography { items })?.ok_or(CslError::NoBibliography)
    }

    pub fn citation(&self, items: &[CslItem], cites: &[Cite]) -> Result<Formatted, CslError> {
        self.cite(items, cites, false)
    }

    pub fn citation_in_text(&self, items: &[CslItem], cites: &[Cite]) -> Result<Formatted, CslError> {
        self.cite(items, cites, true)
    }

    fn cite(&self, items: &[CslItem], cites: &[Cite], in_text: bool) -> Result<Formatted, CslError> {
        let known = cites.iter().filter(|cite| items.iter().any(|item| item.id == cite.id));
        let cites: Vec<CiteItem> = known.map(CiteItem::new).collect();
        if cites.is_empty() {
            return Ok(Formatted::default());
        }
        Ok(self.format("citation", &Citation { items, cites, in_text })?.unwrap_or_default())
    }

    fn format(&self, call: &'static str, asked: &impl Serialize) -> Result<Option<Formatted>, CslError> {
        let made = self.engine.call(call, json(asked)?).map_err(CslError::Engine)?;
        parse(&made)
    }
}

fn json(value: &impl Serialize) -> Result<String, CslError> {
    serde_json::to_string(value).map_err(|e| CslError::Engine(e.to_string()))
}

fn parse<'a, T: Deserialize<'a>>(made: &'a str) -> Result<T, CslError> {
    serde_json::from_str(made).map_err(|e| CslError::Engine(e.to_string()))
}
