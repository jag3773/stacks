use super::*;
use host::VaultIndex;

enum Found {
    Note(PathBuf),
    Folder(PathBuf),
    NoFile,
    Refused(PathBuf, std::io::Error),
}

fn prepare(index: Option<&VaultIndex>, link: &str, from: Option<&Path>, root: &Path, dir: &str, name: &str) -> Found {
    let known = index.and_then(|index| {
        let from = from.and_then(|path| index.vault().relative(path)).unwrap_or_else(store::VaultPath::root);
        index.read(|index| index.resolve(link, &from)).map(|path| index.vault().absolute(&path))
    });
    if let Some(path) = known.filter(|path| path.is_file()) {
        return Found::Note(path);
    }
    let mut folder = root.to_path_buf();
    for part in dir.split('/').filter_map(vault::clean_name) {
        folder = vault::name_taken(&folder, &part).filter(|path| path.is_dir()).unwrap_or_else(|| folder.join(&part));
    }
    if let Some(path) = vault::name_taken(&folder, &format!("{name}.md")) {
        return Found::Note(path);
    }
    if logic::files::is_file_shown(Path::new(link)) {
        return Found::NoFile;
    }
    match fs::create_dir_all(&folder) {
        Ok(()) => Found::Folder(folder),
        Err(e) => Found::Refused(folder, e),
    }
}

pub(super) fn not_there(link: &str) -> &'static str {
    match logic::files::is_file_shown(Path::new(link)) {
        true => tr("File not found", "Fichier introuvable"),
        false => tr("Not created yet", "Pas encore créée"),
    }
}

impl Shell {
    pub(super) fn create_missing(&mut self, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(day) = self.habits.daily.day_named(link, today()) {
            return self.open_daily(day, window, cx);
        }
        let Some(root) = self.vault.clone() else { return };
        let from = self.pane().path.clone();
        let beside = from.as_deref().and_then(Path::parent).map(|dir| vault::rel(&root, dir)).unwrap_or_default();
        let born = logic::wiki::birthplace(link, &beside);
        let Some((dir, name)) = born.and_then(|(dir, name)| Some((dir, vault::clean_name(&name)?))) else {
            let said = tr("This link names no note of the vault", "Ce lien ne nomme aucune note du coffre");
            return self.say(Tone::Info, logic::lang::colon(said, link), cx);
        };
        let dir = dir.unwrap_or_else(|| self.new_note_dir().map(|dir| vault::rel(&root, &dir)).unwrap_or_default());
        let (index, link, title) = (self.indexing.index.clone(), link.to_string(), name.clone());
        let file = link.rsplit('/').next().unwrap_or_default().to_string();
        cx.spawn_in(window, async move |this, cx| {
            let vault = root.clone();
            let work = async move { prepare(index.as_deref(), &link, from.as_deref(), &root, &dir, &name) };
            let found = cx.background_executor().spawn(work).await;
            this.update_in(cx, |this, window, cx| match found {
                _ if this.vault.as_ref() != Some(&vault) => {}
                Found::Note(path) => this.open(&path, window, cx),
                Found::Folder(dir) => {
                    this.fresh_tab(window, cx);
                    this.new_note_at(vault::new_note_text(&title), Some(dir), cx);
                    window.focus(&this.pane().editor.focus_handle(cx), cx);
                }
                Found::NoFile => {
                    let said = format!("{file} {}", tr("is not in the vault", "n'est pas dans le coffre"));
                    this.say(Tone::Info, said, cx);
                }
                Found::Refused(dir, e) => this.fail(tr("Note not created", "Note non créée"), &dir, e, cx),
            })
            .ok();
        })
        .detach();
    }
}
