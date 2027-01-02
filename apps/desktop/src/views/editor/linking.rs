use super::*;
use std::io;

impl Editor {
    fn root_and_folder(&self) -> Option<(&PathBuf, &PathBuf)> {
        self.dirs.last().zip(self.dirs.first())
    }

    pub(super) fn in_cell(&self, link: String, at: usize) -> String {
        let table = md::is_table_line(&self.content[self.line_range(at)]);
        if table { link.replace('|', "\\|") } else { link }
    }

    pub(super) fn link_said(&self, start: usize, name: &str) -> Option<String> {
        let links = self.vault.habits.links;
        let (root, folder) = self.root_and_folder().filter(|_| links.said())?;
        let shown = self.content[..start].ends_with("![[");
        let key = name.to_lowercase();
        let to = if shown { self.vault.images.get(&key) } else { self.vault.sources.get(&key) }?;
        let stem = vault::stem(to);
        let text = (!shown && stem != name).then_some(name);
        let link = links.write(&vault::rel(root, to), &vault::rel(root, folder), true, text, shown, false);
        Some(self.in_cell(link, start))
    }

    pub(super) fn day_link(&self, date: logic::dates::Date) -> String {
        let habits = &self.vault.habits;
        let folder = self.root_and_folder().map(|(root, folder)| vault::rel(root, folder)).unwrap_or_default();
        let to = format!("{}.md", habits.daily.path(date));
        let link = habits.links.write(&to, &folder, !habits.daily.by_path(), None, false, false);
        self.in_cell(link, self.cursor())
    }

    pub(super) fn file_picture(&self, extension: &str, bytes: &[u8]) -> io::Result<String> {
        let (root, folder) = self.root_and_folder().ok_or(io::ErrorKind::NotFound)?;
        let here = vault::rel(root, folder);
        let dir = self.vault.habits.attachments.of(&here).map_or_else(|| folder.clone(), |said| root.join(said));
        fs::create_dir_all(&dir)?;
        let name = vault::save_image(&dir, extension, bytes)?;
        let alone = !self.vault.images.contains_key(&name.to_lowercase());
        let link = self.vault.habits.links.write(&vault::rel(root, &dir.join(&name)), &here, alone, None, true, true);
        Ok(self.in_cell(link, self.cursor()))
    }
}
