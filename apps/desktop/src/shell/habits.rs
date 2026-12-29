//! What the vault's `.obsidian` settings change in the window: where new notes, daily notes and attachments go, how
//! links are written, what searches leave out. They count only where Stacks has no setting of its own. Read when the
//! vault opens, off the UI thread; never written.

use super::*;
use logic::{dates::Date, obsidian::Place};

impl Shell {
    // ponytail: read once, when the vault opens: a change made meanwhile in Obsidian counts at the next opening.
    // Watch the two files if it is asked for; the watcher leaves hidden folders out today.
    pub(super) fn load_habits(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.habits = Default::default();
        let root = root.to_path_buf();
        cx.spawn(async move |this, cx| {
            let from = root.clone();
            let habits = cx.background_executor().spawn(async move { platform::obsidian::habits(&from) }).await;
            this.update(cx, |this, cx| {
                // Another vault may have been opened since.
                if this.vault.as_ref() == Some(&root) {
                    this.habits = std::rc::Rc::new(habits);
                    this.push_names(cx);
                    this.graph_changed(cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The folder of the note shown; the top of the vault for a note with no file yet.
    fn folder_here(&self) -> PathBuf {
        let here = self.pane().path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        here.or_else(|| self.vault.clone()).unwrap_or_default()
    }

    fn placed(&self, place: &Place, beside: &Path) -> Option<PathBuf> {
        let root = self.vault.as_ref()?;
        place
            .of(&vault::rel(root, beside))
            .map(|folder| if folder.is_empty() { root.clone() } else { root.join(folder) })
    }

    /// Where a new note goes, if the vault says it.
    pub(super) fn new_note_dir(&self) -> Option<PathBuf> {
        self.placed(&self.habits.new_notes, &self.folder_here())
    }

    /// Where an attachment of a note of the folder `beside` goes.
    pub(super) fn attachment_dir(&self, beside: &Path) -> PathBuf {
        self.placed(&self.habits.attachments, beside).unwrap_or_else(|| beside.to_path_buf())
    }

    /// The link to the file `to`, for a note of the folder `folder`.
    pub(super) fn link_to(&self, to: &Path, folder: &Path, shown: bool) -> String {
        let Some(root) = &self.vault else { return String::new() };
        let same = |path: &PathBuf| path != to && path.file_name() == to.file_name();
        // A file beside the note is found by its name first, unless the vault asks for whole paths.
        let near = !self.habits.links.said() && to.parent() == Some(folder);
        let alone = near || !self.images.iter().any(same) && !self.notes.iter().any(|note| same(&note.path));
        self.habits.links.write(&vault::rel(root, to), &vault::rel(root, folder), alone, None, shown, false)
    }

    /// Searches, the graph and the notes brought back leave this note out.
    pub(super) fn excluded(&self, path: &Path) -> bool {
        self.habits.excludes_some()
            && self.vault.as_ref().is_some_and(|root| self.habits.excludes(&vault::rel(root, path)))
    }

    /// The file of a day, whether it exists or not.
    pub(super) fn day_file(&self, date: Date) -> PathBuf {
        self.vault.as_deref().unwrap_or(Path::new("")).join(format!("{}.md", self.habits.daily.path(date)))
    }

    /// The note of a day: its file, or, if its name tells the day alone, the note of that name wherever it is.
    pub(super) fn day_note(&self, date: Date) -> Option<PathBuf> {
        let file = self.day_file(date);
        if self.notes.iter().any(|note| note.path == file) || file.is_file() {
            return Some(file);
        }
        if self.habits.daily.by_path() { None } else { self.wiki_path(&self.habits.daily.name(date)) }
    }

    /// Opens the note of a day, or creates it, from the template for it if there is one.
    pub(super) fn open_daily(&mut self, date: Date, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        self.nav.give_note_room();
        if let Some(path) = self.day_note(date) {
            return self.open(&path, window, cx);
        }
        let dir = self.day_file(date).parent().map_or(root.clone(), Path::to_path_buf);
        let name = self.habits.daily.name(date);
        let said = self.habits.daily.template.as_ref().map(|path| {
            root.join(if path.to_lowercase().ends_with(".md") { path.clone() } else { format!("{path}.md") })
        });
        let template = said.filter(|path| path.is_file()).or_else(|| self.daily_template());
        if let Err(e) = fs::create_dir_all(&dir) {
            return self.fail(tr("Note not created", "Note non créée"), &dir, e, cx);
        }
        if let Some(template) = template
            && self.create_from(&template, &name, &dir, date, window, cx).is_some()
        {
            return;
        }
        self.fresh_tab(window, cx);
        self.new_note_at(vault::new_note_text(&name), Some(dir), cx);
        window.focus(&self.pane().editor.focus_handle(cx), cx);
    }

    /// What the settings page says of the daily notes: the file of today, and who chose its name.
    pub(super) fn daily_said(&self) -> String {
        let said = if self.habits.daily == Default::default() { "" } else { from_obsidian() };
        format!("{}.md{said}", self.habits.daily.path(today()))
    }

    /// Where new notes go, if the vault says it.
    pub(super) fn new_notes_said(&self) -> Option<String> {
        let folder = match &self.habits.new_notes {
            Place::Unsaid => return None,
            Place::Beside(_) => tr("The folder of the open note", "Le dossier de la note ouverte").to_string(),
            Place::Folder(folder) if folder.is_empty() => tr("The top of the vault", "La racine du coffre").to_string(),
            Place::Folder(folder) => folder.clone(),
        };
        Some(folder + from_obsidian())
    }
}

fn from_obsidian() -> &'static str {
    tr(" · from the Obsidian settings of this vault", " · selon les réglages Obsidian de ce coffre")
}
