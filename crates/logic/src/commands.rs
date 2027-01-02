use crate::lang::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Group {
    Block,
    Table,
    Diagram,
    Format,
    Note,
    Library,
    Create,
    Go,
    Vault,
    Look,
    App,
}

impl Group {
    pub fn title(self, here: bool) -> &'static str {
        match (self, here) {
            (Group::Block, true) => tr("This block", "Ce bloc"),
            (Group::Block, false) => tr("Block", "Bloc"),
            (Group::Table, true) => tr("This table", "Ce tableau"),
            (Group::Table, false) => tr("Table", "Tableau"),
            (Group::Diagram, true) => tr("This diagram", "Ce schéma"),
            (Group::Diagram, false) => tr("Diagram", "Schéma"),
            (Group::Format, _) => tr("Formatting", "Mise en forme"),
            (Group::Note, _) => "Note",
            (Group::Library, _) => tr("Library", "Bibliothèque"),
            (Group::Create, _) => tr("Create", "Créer"),
            (Group::Go, _) => tr("Go to", "Aller à"),
            (Group::Vault, _) => tr("Vault", "Coffre"),
            (Group::Look, _) => tr("Appearance", "Apparence"),
            (Group::App, _) => "Stacks",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub action: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub group: Group,
    pub keys: String,
    pub pinned: bool,
    pub also: &'static str,
}

impl Command {
    pub fn named(&self, query: &str) -> bool {
        let query = crate::lang::fold(query.trim());
        let label = crate::lang::fold(self.label);
        let short = label.split_once(" (").map_or(label.as_str(), |(short, _)| short);
        label == query || short == query
    }
}

pub fn arrange(mut list: Vec<Command>, here: Option<Group>) -> (Vec<Command>, usize) {
    list.sort_by_key(|c| (Some(c.group) != here, c.group));
    let count = list.iter().take_while(|c| Some(c.group) == here).count();
    (list, count)
}

pub fn keycaps(keys: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = keys;
    while let Some(sign) = rest.chars().next().filter(|c| "⌃⌥⇧⌘".contains(*c)) {
        out.push(sign.into());
        rest = &rest[sign.len_utf8()..];
        rest = rest.strip_prefix('+').filter(|word| !word.is_empty()).unwrap_or(rest);
    }
    while !rest.is_empty() {
        match rest.find('+') {
            Some(0) => {
                out.push("+".into());
                rest = rest[1..].strip_prefix('+').unwrap_or(&rest[1..]);
            }
            Some(at) => {
                out.push(rest[..at].to_string());
                rest = &rest[at + 1..];
            }
            None => {
                out.push(rest.to_string());
                rest = "";
            }
        }
    }
    for key in &mut out {
        let sign = match key.as_str() {
            "Up" | "Haut" => "↑",
            "Down" | "Bas" => "↓",
            "Left" | "Gauche" => "←",
            "Right" | "Droite" => "→",
            "Backspace" | "Retour arrière" => "⌫",
            _ => continue,
        };
        *key = sign.to_string();
    }
    out
}

pub fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Reveal in Finder", "Afficher dans le Finder")
    } else if cfg!(windows) {
        tr("Show in Explorer", "Afficher dans l'Explorateur")
    } else {
        tr("Show in the file manager", "Afficher dans le gestionnaire de fichiers")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(action: &'static str, group: Group) -> Command {
        Command { action, label: action, icon: "", group, keys: String::new(), pinned: false, also: "" }
    }

    #[test]
    fn puts_the_group_of_the_view_first() {
        let list = vec![
            command("a", Group::Note),
            command("b", Group::Table),
            command("c", Group::Go),
            command("d", Group::Table),
        ];
        let (sorted, here) = arrange(list.clone(), Some(Group::Table));
        assert_eq!(sorted.iter().map(|c| c.action).collect::<Vec<_>>(), ["b", "d", "a", "c"]);
        assert_eq!(here, 2);
        let (plain, here) = arrange(list, None);
        assert_eq!(plain.iter().map(|c| c.action).collect::<Vec<_>>(), ["b", "d", "a", "c"]);
        assert_eq!(here, 0);
    }

    #[test]
    fn a_command_answers_to_its_name_without_the_brackets_that_end_it() {
        let import = command("Import bibliography file (CSL-JSON, BibTeX, RIS)", Group::Library);
        assert!(import.named("Import bibliography file (CSL-JSON, BibTeX, RIS)"));
        assert!(import.named("import bibliography file "));
        assert!(!import.named("Import bibliography"), "that may be the name of a note");
        assert!(!import.named(""));
        assert!(!command("(odd)", Group::Library).named(""));
    }

    #[test]
    fn splits_keys_into_caps() {
        assert_eq!(keycaps("Ctrl+Shift+C"), ["Ctrl", "Shift", "C"]);
        assert_eq!(keycaps("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(keycaps("F10"), ["F10"]);
        assert_eq!(keycaps("Alt+Haut"), ["Alt", "↑"]);
        assert!(keycaps("").is_empty());
        assert_eq!(keycaps("⇧⌘C"), ["⇧", "⌘", "C"]);
        assert_eq!(keycaps("⌘+"), ["⌘", "+"]);
        assert_eq!(keycaps("⌘+click"), ["⌘", "click"]);
        assert_eq!(keycaps("⌘+⇧+click"), ["⌘", "⇧", "click"]);
        assert_eq!(keycaps("⌥⌘Début"), ["⌥", "⌘", "Début"]);
        assert_eq!(keycaps("⌫"), ["⌫"]);
    }
}
