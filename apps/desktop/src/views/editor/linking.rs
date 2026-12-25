//! The links the editor writes by itself, and where a pasted picture goes: as the vault says (`logic::obsidian`).

use super::*;
use std::io;

impl Editor {
    /// The top of the vault and the folder of the note.
    fn root_and_folder(&self) -> Option<(&PathBuf, &PathBuf)> {
        self.dirs.last().zip(self.dirs.first())
    }

    /// A link ready for the line of `at`: the bar of `[[path|name]]` would end the cell of a table.
    pub(super) fn in_cell(&self, link: String, at: usize) -> String {
        let table = md::is_table_line(&self.content[self.line_range(at)]);
        if table { link.replace('|', "\\|") } else { link }
    }

    /// The link to the note or picture `name`, chosen for the `[[` that ends at `start`. `None` when the vault says
    /// nothing, or the file is not known: the name is then written as it is.
    pub(super) fn link_said(&self, start: usize, name: &str) -> Option<String> {
        let links = self.vault.habits.links;
        let (root, folder) = self.root_and_folder().filter(|_| links.said())?;
        let shown = self.content[..start].ends_with("![[");
        let key = name.to_lowercase();
        let to = if shown { self.vault.images.get(&key) } else { self.vault.sources.get(&key) }?;
        let stem = vault::stem(to);
        // Of two notes with one name, the list has a single entry: the one that a name alone reaches.
        let text = (!shown && stem != name).then_some(name);
        let link = links.write(&vault::rel(root, to), &vault::rel(root, folder), true, text, shown, false);
        Some(self.in_cell(link, start))
    }

    /// The link to the note of a day.
    pub(super) fn day_link(&self, date: logic::dates::Date) -> String {
        let habits = &self.vault.habits;
        let folder = self.root_and_folder().map(|(root, folder)| vault::rel(root, folder)).unwrap_or_default();
        let to = format!("{}.md", habits.daily.path(date));
        let link = habits.links.write(&to, &folder, !habits.daily.by_path(), None, false, false);
        self.in_cell(link, self.cursor())
    }

    /// Saves a pasted picture beside the note or where the vault says, and gives the link that shows it.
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
