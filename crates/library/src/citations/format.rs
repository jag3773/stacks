use std::sync::{Arc, Mutex, PoisonError};

use logic::lang::tr;

use super::{Copied, Kind, Scope, records};
use crate::{
    csl::{BUNDLED_STYLE, BUNDLED_STYLE_TITLE, Cite, CslProcessor},
    js::trim,
    settings::{Settings, setting_path},
    traits::{LibraryError, VaultAccess},
};

type Cached = ((String, String), Arc<CslProcessor>);

#[derive(Default)]
pub struct Citations {
    cached: Mutex<Option<Cached>>,
}

impl Citations {
    pub fn processor(&self, vault: &dyn VaultAccess, settings: &Settings) -> Result<Arc<CslProcessor>, LibraryError> {
        let style = tr("citation style", "style de citation");
        let style = read_setting(vault, &settings.citation_style, style)?.unwrap_or_else(|| BUNDLED_STYLE.to_string());
        let locale = tr("citation locale", "fichier de langue des citations");
        let locale = read_setting(vault, &settings.citation_locale, locale)?.unwrap_or_default();
        let key = (style, locale);
        let mut cached = self.cached.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((known, processor)) = cached.as_ref()
            && *known == key
        {
            return Ok(processor.clone());
        }
        let locales: Vec<&str> = Some(key.1.as_str()).filter(|xml| !xml.is_empty()).into_iter().collect();
        let processor = Arc::new(CslProcessor::new(&key.0, &locales, None)?);
        *cached = Some((key, processor.clone()));
        Ok(processor)
    }

    pub fn format(
        &self,
        vault: &dyn VaultAccess,
        settings: &Settings,
        scope: &Scope,
        kind: Kind,
    ) -> Result<Copied, LibraryError> {
        let (items, skipped) = records(&scope.sources, &settings.property_names);
        if items.is_empty() {
            let why = tr("no references with a citekey in", "aucune référence avec une clé de citation dans");
            return Err(LibraryError::Invalid(format!("{why} {}.", scope.label)));
        }
        let processor = self.processor(vault, settings)?;
        let formatted = match kind {
            Kind::Citation => {
                let cites: Vec<Cite> = items.iter().map(|item| Cite::new(&item.id)).collect();
                processor.citation(&items, &cites)?
            }
            Kind::Bibliography => processor.bibliography(&items)?,
        };
        let style = processor.title().unwrap_or(BUNDLED_STYLE_TITLE).to_string();
        Ok(Copied { kind, formatted, items, skipped, missing: scope.missing.clone(), style })
    }
}

fn read_setting(vault: &dyn VaultAccess, setting: &str, what: &str) -> Result<Option<String>, LibraryError> {
    if trim(setting).is_empty() {
        return Ok(None);
    }
    let path = setting_path(setting);
    let text = path.as_ref().and_then(|path| vault.read(path).ok());
    text.map(Some).ok_or_else(|| {
        let shown = path.map_or_else(|| trim(setting).to_string(), |path| path.to_string());
        LibraryError::Invalid(format!(
            "{} {what} {shown}. {}",
            tr("couldn't read the", "impossible de lire le"),
            tr("Check the path in the Stacks settings.", "Vérifiez le chemin dans les réglages de Stacks.")
        ))
    })
}
