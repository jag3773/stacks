#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Updates {
    #[default]
    Install,
    Tell,
    Off,
}

impl Updates {
    pub const ALL: [Updates; 3] = [Updates::Install, Updates::Tell, Updates::Off];

    pub fn key(self) -> &'static str {
        match self {
            Updates::Install => "install",
            Updates::Tell => "tell",
            Updates::Off => "off",
        }
    }

    fn of(key: &str) -> Self {
        Self::ALL.into_iter().find(|u| u.key() == key).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub theme: String,
    pub font: String,
    pub mono: String,
    pub size: f32,
    pub updates: Updates,
    pub page: String,
    pub wide: String,
    pub bar: String,
    pub motion: String,
    pub rename: String,
    pub vim: String,
    pub agents: String,
}

impl Prefs {
    pub const SIZE: f32 = 16.;

    pub fn parse(text: &str) -> Self {
        let mut prefs = Self {
            theme: String::new(),
            font: String::new(),
            mono: String::new(),
            size: Self::SIZE,
            updates: Updates::default(),
            page: String::new(),
            wide: String::new(),
            bar: String::new(),
            motion: String::new(),
            rename: String::new(),
            vim: String::new(),
            agents: String::new(),
        };
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "theme" => prefs.theme = value.into(),
                "font" => prefs.font = value.into(),
                "mono" => prefs.mono = value.into(),
                "size" => prefs.size = value.parse().ok().filter(|s: &f32| s.is_finite()).unwrap_or(Self::SIZE),
                "updates" => prefs.updates = Updates::of(value),
                "page" => prefs.page = value.into(),
                "wide" => prefs.wide = value.into(),
                "bar" => prefs.bar = value.into(),
                "motion" => prefs.motion = value.into(),
                "rename" => prefs.rename = value.into(),
                "vim" => prefs.vim = value.into(),
                "agents" => prefs.agents = value.into(),
                _ => {}
            }
        }
        prefs.size = prefs.size.clamp(11., 32.);
        prefs
    }

    pub fn to_text(&self) -> String {
        let mut text = format!("theme={}\nfont={}\nmono={}\nsize={}\n", self.theme, self.font, self.mono, self.size);
        if self.updates != Updates::default() {
            text.push_str(&format!("updates={}\n", self.updates.key()));
        }
        let chosen = [
            ("page", &self.page),
            ("wide", &self.wide),
            ("bar", &self.bar),
            ("motion", &self.motion),
            ("rename", &self.rename),
            ("vim", &self.vim),
            ("agents", &self.agents),
        ];
        for (key, value) in chosen {
            if !value.is_empty() {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_settings() {
        let prefs = Prefs::parse("theme=Dracula\nfont=Inter\nsize=99\nbogus\nmono=\n");
        assert_eq!((prefs.theme.as_str(), prefs.font.as_str(), prefs.mono.as_str()), ("Dracula", "Inter", ""));
        assert_eq!((prefs.size, Prefs::parse("size=NaN").size), (32., 16.));
        assert_eq!(Prefs::parse(&prefs.to_text()), prefs);
        for (text, updates) in [
            ("", Updates::Install),
            ("updates=on\n", Updates::Install),
            ("updates=tell\n", Updates::Tell),
            ("updates=off\n", Updates::Off),
        ] {
            let prefs = Prefs::parse(text);
            assert_eq!(prefs.updates, updates);
            assert_eq!(Prefs::parse(&prefs.to_text()), prefs);
        }
        assert!(!prefs.to_text().contains("updates="));
        let wide = Prefs::parse("page=wide\nwide=column\n");
        assert_eq!((wide.page.as_str(), wide.wide.as_str()), ("wide", "column"));
        assert_eq!(Prefs::parse(&wide.to_text()), wide);
        let still = Prefs::parse("motion=off\n");
        assert_eq!(still.motion, "off");
        assert_eq!(Prefs::parse(&still.to_text()), still);
        assert!(!prefs.to_text().contains("motion="));
        let rename = Prefs::parse("rename=on\n");
        assert_eq!((rename.rename.as_str(), prefs.rename.as_str()), ("on", ""));
        assert_eq!(Prefs::parse(&rename.to_text()), rename);
        let vim = Prefs::parse("vim=on\n");
        assert_eq!((vim.vim.as_str(), prefs.vim.as_str()), ("on", ""));
        assert_eq!(Prefs::parse(&vim.to_text()), vim);
        let agents = Prefs::parse("agents=read-only\n");
        assert_eq!((agents.agents.as_str(), prefs.agents.as_str()), ("read-only", ""));
        assert_eq!(Prefs::parse(&agents.to_text()), agents);
        assert!(!prefs.to_text().contains("page=") && !prefs.to_text().contains("wide="));
    }
}
