use super::*;

pub(super) const SHOWN: usize = 8;

pub(super) type Command = (&'static str, &'static str, &'static str, &'static str, &'static str);

pub(super) const COMMANDS: &[Command] = &[
    ("h1", "Heading 1", "Titre 1", "# ", ""),
    ("h2", "Heading 2", "Titre 2", "## ", ""),
    ("h3", "Heading 3", "Titre 3", "### ", ""),
    ("list", "Bullet list", "Liste à puces", "- ", ""),
    ("num", "Numbered list", "Liste numérotée", "1. ", ""),
    ("todo", "Task", "Tâche à cocher", "- [ ] ", ""),
    ("table", "Table", "Tableau", "", ""),
    ("date", "Today's date", "Date du jour", "", ""),
    ("meta", "Front matter: tags, aliases", "En-tête : tags, alias", "", ""),
    ("note", "Panel: note", "Panneau : note", "> [!NOTE]\n> ", ""),
    ("tip", "Panel: tip", "Panneau : astuce", "> [!TIP]\n> ", ""),
    ("important", "Panel: important", "Panneau : important", "> [!IMPORTANT]\n> ", ""),
    ("warning", "Panel: warning", "Panneau : attention", "> [!WARNING]\n> ", ""),
    ("caution", "Panel: danger", "Panneau : danger", "> [!CAUTION]\n> ", ""),
    ("quote", "Quote", "Citation", "> ", ""),
    ("code", "Code block", "Bloc de code", "```\n", "\n```"),
    ("mermaid", "Mermaid diagram", "Diagramme Mermaid", "```mermaid\n", "\n```"),
    ("math", "Formula", "Formule", "$$\n", "\n$$"),
    ("rule", "Divider", "Séparateur", "---\n", ""),
    ("link", "Link to a note", "Lien vers une note", "[[", ""),
    ("image", "Picture or diagram", "Image ou schéma", "![[", ""),
];

#[derive(Clone)]
pub(super) enum Choice<'a> {
    Name(&'a str),
    Command(&'static Command),
    Date(&'static str, &'static str, logic::dates::Date),
    Word(&'static Word),
    Column(&'static str, &'a str),
    Anchor(String),
    Source(&'a Citable),
}

impl Editor {
    pub(super) fn popup_at(&self, panel: Size<Pixels>) -> Option<Point<Pixels>> {
        let c = self.cursor();
        let row = &self.rows[self.row_at(c)?];
        let p = row.pos(c - row.start);
        let top = self.origin.y + row.y + row.pad + p.y;
        let (below, above) = (top + row.lh + px(4.), top - panel.height - px(4.));
        let fits = below + panel.height <= self.viewport.bottom() - FOOTER || above < self.viewport.top();
        let x = (self.origin.x + p.x).min(self.viewport.right() - panel.width - px(8.));
        Some(point(x.max(self.viewport.left()), if fits { below } else { above }))
    }

    pub(super) fn completion(&self) -> Option<(usize, Vec<Choice<'_>>)> {
        if !self.typing || !self.sel.is_empty() || !self.more.is_empty() || self.vim_commands() {
            return None;
        }
        let c = self.cursor();
        let line = self.line_range(c).start;
        let before = &self.content[line..c];
        let found = match self.formula_cell(c) {
            Some(_) => self.formulas(c),
            None => self
                .names(before, c)
                .or_else(|| self.sources(c))
                .or_else(|| self.commands(before, c, line))
                .or_else(|| self.days(before, c, line)),
        };
        let (start, items) = found?;
        (!items.is_empty() && self.ac_dismissed != Some(start)).then_some((start, items))
    }

    pub(super) fn names(&self, before: &str, c: usize) -> Option<(usize, Vec<Choice<'_>>)> {
        let open = before.rfind("[[")?;
        let query = &before[open + 2..];
        if query.contains("]]") || query.contains('|') {
            return None;
        }
        if let Some((note, anchor)) = query.split_once('#') {
            return Some((c - anchor.len(), self.anchors(note, anchor)));
        }
        let start = c - query.len();
        let query = query.to_lowercase();
        let embed = before[..open].ends_with('!');
        let mut items: Vec<&str> = match embed {
            true => self.vault.images.values().filter_map(|p| p.file_name()?.to_str()).collect(),
            false => self.vault.notes.iter().map(String::as_str).collect(),
        };
        items.retain(|name| name.to_lowercase().contains(&query));
        if embed {
            items.sort_unstable_by_key(|name| name.to_lowercase());
        }
        items.truncate(6);
        Some((start, items.into_iter().map(Choice::Name).collect()))
    }

    fn anchors(&self, note: &str, query: &str) -> Vec<Choice<'_>> {
        let text = self
            .vault
            .sources
            .get(&note.trim().to_lowercase())
            .and_then(|path| fs::read_to_string(path).ok())
            .unwrap_or_default();
        let wanted = query.to_lowercase();
        let mut found: Vec<String> = match wanted.strip_prefix('^') {
            Some(id) => logic::embed::block_ids(&text)
                .into_iter()
                .filter(|b| b.to_lowercase().contains(id))
                .map(|b| format!("^{b}"))
                .collect(),
            None => md::headings(&text)
                .into_iter()
                .filter(|(_, label, _)| label.to_lowercase().contains(&wanted))
                .map(|(_, label, _)| label.to_string())
                .collect(),
        };
        found.truncate(SHOWN);
        found.into_iter().map(Choice::Anchor).collect()
    }

    pub(super) fn commands(&self, before: &str, c: usize, line: usize) -> Option<(usize, Vec<Choice<'_>>)> {
        let slash = before.rfind('/')?;
        let query = before[slash + 1..].to_lowercase();
        let starts_word = before[..slash].chars().next_back().is_none_or(char::is_whitespace);
        if !starts_word || !query.chars().all(char::is_alphanumeric) || self.in_code(line) {
            return None;
        }
        let mut items: Vec<&'static Command> = COMMANDS
            .iter()
            .filter(|(name, en, fr, ..)| name.starts_with(&query) || tr(en, fr).to_lowercase().contains(&query))
            .collect();
        items.sort_by_key(|(name, ..)| !name.starts_with(&query));
        Some((c - query.len(), items.into_iter().map(Choice::Command).collect()))
    }

    pub(super) fn days(&self, before: &str, c: usize, line: usize) -> Option<(usize, Vec<Choice<'_>>)> {
        let at = before.rfind('@')?;
        let query = &before[at + 1..];
        let starts_word = before[..at].chars().next_back().is_none_or(char::is_whitespace);
        if !starts_word
            || !query.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '\'' | '’'))
            || self.in_code(line)
        {
            return None;
        }
        let items = logic::dates::dates(query, platform::clock::today())
            .into_iter()
            .map(|(en, fr, date)| Choice::Date(en, fr, date));
        Some((c - query.len(), items.collect()))
    }

    pub(super) fn accept_completion(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((start, items)) = self.completion() else {
            return false;
        };
        let c = self.cursor();
        match items[self.ac_index.min(items.len() - 1)].clone() {
            Choice::Name(name) => {
                let name = name.to_string();
                let rest = &self.content[c..self.line_range(c).end];
                if (rest.starts_with('|') || rest.starts_with("\\|")) && rest.contains("]]") {
                    let end = start + name.len() + rest.find("]]").map_or(0, |i| i + 2);
                    self.edit(start..c, &name, cx);
                    self.move_to(end, cx);
                    return true;
                }
                let closed = self.content[c..].starts_with("]]");
                if let Some(link) = self.link_said(start, &name) {
                    let from = start - if link.starts_with('!') { 3 } else { 2 };
                    self.push_undo(true);
                    self.edit(from..c + if closed { 2 } else { 0 }, &link, cx);
                    return true;
                }
                self.edit(start..c, &format!("{name}]]"), cx);
                if closed {
                    let end = self.cursor();
                    self.splice(end..end + 2, "", cx);
                }
            }
            Choice::Anchor(text) => {
                let closed = self.content[c..].starts_with("]]");
                self.edit(start..c, &format!("{text}]]"), cx);
                if closed {
                    let end = self.cursor();
                    self.splice(end..end + 2, "", cx);
                }
            }
            Choice::Source(source) => self.choose_source(source.clone(), cx),
            Choice::Word(&(name, _, _, after)) => {
                self.push_undo(true);
                self.edit(start..c, &format!("{name}{after}"), cx);
                self.typing = true;
            }
            Choice::Column(letter, _) => {
                self.push_undo(true);
                self.edit(start..c, letter, cx);
            }
            Choice::Date(_, _, date) => {
                self.push_undo(true);
                let link = self.day_link(date);
                self.edit(start - 1..c, &link, cx);
            }
            Choice::Command(&(name, _, _, before, after)) => {
                let slash = start - 1;
                self.push_undo(true);
                if name == "table" {
                    self.edit(slash..c, "", cx);
                    self.grid = Some((3, 3));
                    self.grid_typed.clear();
                    return true;
                }
                if name == "meta" {
                    self.edit(slash..c, "", cx);
                    if md::front_matter(&self.content) == 0 {
                        self.edit(0..0, "---\ntags: []\naliases: []\n---\n", cx);
                    }
                    let block = &self.content[..md::front_matter(&self.content)];
                    let at = block.find("tags: [").map_or("---\n".len(), |i| i + "tags: [".len());
                    self.move_to(at, cx);
                    return true;
                }
                if name == "date" {
                    self.edit(slash..c, &logic::lang::date_name(platform::clock::today()), cx);
                    return true;
                }
                let line = self.line_range(c);
                let inline = before.ends_with("[[") || self.content[line.start..slash].trim().is_empty();
                let lead = if inline { "" } else { "\n" };
                let tail = if after.is_empty() || c == line.end { "" } else { "\n" };
                self.edit(slash..c, &format!("{lead}{before}{after}{tail}"), cx);
                self.move_to(slash + lead.len() + before.len(), cx);
                self.typing = true;
            }
        }
        true
    }
}
