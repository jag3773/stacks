use std::path::PathBuf;

use logic::sync::filter::Rules;
use sync::{SyncError, engine::Engine};

use crate::settings::Settings;

type Adapt = Box<dyn Fn(Vec<String>) -> Vec<String> + Send>;

pub struct Following {
    root: PathBuf,
    adapt: Adapt,
}

impl Following {
    pub fn new(settings: &Settings, adapt: impl Fn(Vec<String>) -> Vec<String> + Send + 'static) -> Following {
        Following { root: settings.root.clone(), adapt: Box::new(adapt) }
    }

    pub fn rules(&self, settings: &Settings) -> Result<Rules, SyncError> {
        self.parse(&settings.rules)
    }

    pub fn follow(&self, engine: &mut Engine) -> Result<Option<Rules>, SyncError> {
        let Some(now) = Settings::load(&self.root)? else { return Ok(None) };
        for before in &now.unapplied {
            engine.leave_out(&self.parse(before)?)?;
        }
        let rules = self.rules(&now)?;
        let new = (rules.lines() != engine.rules().lines()).then(|| rules.clone());
        if new.is_some() || !now.unapplied.is_empty() {
            engine.set_rules(rules);
        }
        if !now.unapplied.is_empty() {
            Settings::change(&self.root, |settings| {
                settings.unapplied.retain(|rules| !now.unapplied.contains(rules));
            })?;
        }
        Ok(new)
    }

    fn parse(&self, lines: &[String]) -> Result<Rules, SyncError> {
        Rules::parse((self.adapt)(lines.to_vec())).map_err(|e| SyncError::State(e.to_string()))
    }
}
