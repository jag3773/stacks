//! What the library adds to the menu of files: the same commands as its own, on what the menu is about.

use ::library::citations::Kind;
use store::VaultPath;

use super::*;
use crate::views::nav::Do;

impl Shell {
    /// The files of the menu, by their names in the vault, that are references.
    fn sources_of(&self, files: &[PathBuf]) -> Vec<VaultPath> {
        let Some(shelf) = &self.library.shelf else { return Vec::new() };
        let paths = files.iter().filter_map(|path| shelf.index().vault().relative(path));
        paths.filter(|path| shelf.library.is_reference(path)).collect()
    }

    /// The folder of the menu, when references are in it or around it.
    fn folder_of_sources(&self, files: &[PathBuf]) -> Option<VaultPath> {
        let shelf = self.library.shelf.as_ref()?;
        let [folder] = files else { return None };
        let folder = shelf.index().vault().relative(folder).filter(|_| self.dirs.contains(folder))?;
        let references = VaultPath::new(shelf.library.settings().references_folder.trim_matches('/')).ok()?;
        (folder.is_in(&references) || references.is_in(&folder)).then_some(folder)
    }

    pub(super) fn library_entries(&self, files: &[PathBuf]) -> Vec<(&'static str, Do)> {
        let batch = (command_table::label::<BatchEdit>(), Do::EditReferences);
        match self.sources_of(files).len() {
            0 if self.folder_of_sources(files).is_some() => vec![batch],
            0 => Vec::new(),
            1 if files.len() == 1 => vec![
                (tr("Refresh metadata", "Actualiser les métadonnées"), Do::RefreshSource),
                (tr("Find the PDF", "Trouver le PDF"), Do::FindPdf),
                (tr("Copy the citation", "Copier la citation"), Do::CopyCitation),
                (tr("Send the PDF to the tablet", "Envoyer le PDF sur la tablette"), Do::SendToTablet),
                batch,
            ],
            _ => vec![batch],
        }
    }

    pub(super) fn library_menu(&mut self, what: Do, files: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let notes = self.sources_of(files);
        if matches!(what, Do::EditReferences) {
            let aim = match self.folder_of_sources(files) {
                Some(folder) => library_batch::Aim::Folder(folder),
                None => library_batch::Aim::Notes(notes),
            };
            return self.batch_edit(aim, None, window, cx);
        }
        let Some(note) = notes.first().cloned() else { return };
        match what {
            Do::RefreshSource => self.refresh_note(note, window, cx),
            Do::FindPdf => self.find_pdf_of(note, window, cx),
            Do::CopyCitation => {
                self.copy_formatted(vec![note], Kind::Citation, library_citations::Form::Text, window, cx)
            }
            Do::SendToTablet => self.send_note(note, window, cx),
            _ => {}
        }
    }
}
