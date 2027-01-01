use crate::lang::fold;

pub const NAMES: [&str; 5] = ["daily", "journal", "today", "note du jour", "aujourd'hui"];

fn is_daily_name(stem: &str) -> bool {
    NAMES.contains(&fold(stem).as_str())
}

pub fn pick<'a, T>(templates: impl IntoIterator<Item = (T, &'a str)>) -> Option<T> {
    templates.into_iter().find(|(_, stem)| is_daily_name(stem)).map(|(item, _)| item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_daily_template_by_its_name() {
        assert!(is_daily_name("Daily") && is_daily_name("Journal") && is_daily_name("Aujourd'hui"));
        assert!(is_daily_name("Note du jour") && is_daily_name("Today"));
        assert!(!is_daily_name("Réunion") && !is_daily_name("Notes du jour"));
        let paths = ["/v/Templates/Réunion.md", "/v/Templates/Journal.md"];
        let found = pick(paths.iter().map(|p| (*p, p.rsplit(['/', '.']).nth(1).unwrap())));
        assert_eq!(found, Some("/v/Templates/Journal.md"));
        assert!(pick([("/v/Templates/Réunion.md", "Réunion")]).is_none());
    }
}
