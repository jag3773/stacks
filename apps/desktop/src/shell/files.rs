//! File operations from the side panel: new folder, move, rename, trash, and what follows on disk.

use super::*;
use crate::views::nav::*;
use gpui::{Context, Window};
use logic::lang::{colon, quoted, tr};
use platform::config;
use std::path::{Path, PathBuf};
use store::vault;

impl Shell {
    /// Ctrl+Shift+N: new folder in the tree, next to the selection.
    pub(super) fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        if self.nav.panel() == Panel::Rail || self.nav.mode() != Mode::Tree {
            self.show_nav(Mode::Tree, false, window, cx);
        }
        self.menu_do(Do::NewFolder, self.nav.sel().clone(), window, cx);
    }

    /// A disk operation on `path` failed: what was tried, on which file, and why.
    pub(super) fn fail(&mut self, what: &str, path: &Path, e: std::io::Error, cx: &mut Context<Self>) {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        self.say(Tone::Failed, colon(format!("{what} {}", quoted(name)), logic::lang::io_reason(&e)), cx);
    }

    /// Moves everything that was dragged into the folder `dir`.
    pub(super) fn move_all(&mut self, from: &[PathBuf], dir: &Path, cx: &mut Context<Self>) {
        from.iter().for_each(|path| self.move_into(path, dir, cx));
        self.nav.clear_marked();
    }

    /// Moves the note or folder `from` into the folder `dir`.
    pub(super) fn move_into(&mut self, from: &Path, dir: &Path, cx: &mut Context<Self>) {
        // Already in this folder, or folder dropped into itself: nothing to do.
        if from.parent() == Some(dir) || dir.starts_with(from) {
            return;
        }
        let Some(name) = from.file_name() else {
            return;
        };
        let to = dir.join(name);
        self.flush(cx);
        self.nav.open_dir(dir.to_path_buf());
        let what = tr("Not moved", "Déplacement impossible");
        self.carry(renames::Change { path: from.to_path_buf(), to: Some(to), what, ..Default::default() }, cx);
    }

    /// `from` became `to` on disk: everything the app knows about it follows.
    pub(super) fn relocate(&mut self, from: &Path, to: &Path, reload: bool, cx: &mut Context<Self>) {
        self.touched(from);
        self.touched(to);
        self.history.rename(from, to);
        crate::views::sheet::move_tables(from, to);
        let shift = |p: &PathBuf| match p.strip_prefix(from) {
            Ok(rest) if rest.as_os_str().is_empty() => to.to_path_buf(),
            Ok(rest) => to.join(rest),
            Err(_) => p.clone(),
        };
        self.library_list_moved(from, to, cx);
        self.tablet_follows(from, to, cx);
        self.move_notes(shift);
        self.dirs = self.dirs.iter().map(shift).collect();
        self.images = self.images.iter().map(shift).collect();
        self.recent = self.recent.iter().map(shift).collect();
        self.closed = self.closed.iter().map(shift).collect();
        // Icons follow their note or folder, and what it contains.
        self.change_icons(|icons| vault::move_icons(icons, from, to), cx);
        self.move_lists(shift, cx);
        self.move_layouts(from, to, cx);
        self.nav.set_open(self.nav.open().iter().map(shift).collect());
        self.each_pane(|this| {
            if let Some(file) = this.pane_mut().file_mut() {
                file.path = shift(&file.path);
                if let super::FileKind::Sheet(sheet) = &file.kind {
                    let moved = file.path.clone();
                    sheet.update(cx, |sheet, _| sheet.moved(moved));
                }
            }
            // A picture is read under its new name from now on.
            if let Some(FileView { path, kind: FileKind::Image }) = this.pane().file() {
                this.follow_alone(&path.clone(), cx);
            }
            this.pane_mut().new_dir = this.pane_mut().new_dir.as_ref().map(shift);
            this.pane_mut().path = this.pane_mut().path.as_ref().map(shift);
            if reload && this.pane().path.as_deref() == Some(to) {
                this.reload(cx);
            }
        });
        // The selection keeps to its file, and the tree stays as it is unfolded: what the app files by itself must not
        // move it. A move that was asked for is shown by its caller.
        self.nav.set_sel(self.nav.sel().as_ref().map(shift));
        self.nav.set_followed(self.nav.followed().as_ref().map(shift));
        self.files_changed(cx);
    }

    /// Moves the note or folder to the vault's trash (`.trash`).
    pub(super) fn trash(&mut self, root: &Path, path: &Path, cx: &mut Context<Self>) {
        // What is being typed goes with the note: it is there when the note comes back.
        self.each_pane(|this| {
            if this.pane().path.as_ref().is_some_and(|open| open.starts_with(path)) {
                this.keep_card(cx);
            }
        });
        self.flush(cx);
        let trashed = match vault::trash(root, path) {
            Ok(trashed) => trashed,
            Err(e) => return self.fail(tr("Not moved to the trash", "Mise à la corbeille impossible"), path, e, cx),
        };
        // What is kept for a table goes with it, and comes back with it.
        crate::views::sheet::move_tables(path, &trashed);
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.say_undoable(
            Tone::Done,
            format!("{} {}", tr("Moved to the trash:", "Mis à la corbeille :"), quoted(name)),
            Some((trashed, path.to_path_buf())),
            cx,
        );
        self.history.remove(path);
        let gone = |p: &PathBuf| p.starts_with(path);
        self.touched(path);
        self.forget_notes(gone);
        self.dirs.retain(|d| !gone(d));
        self.images.retain(|p| !gone(p));
        self.recent.retain(|p| !gone(p));
        self.nav.set_sel(None);
        self.each_pane(|this| {
            if this.pane().file_path().is_some_and(gone) {
                this.set_file(None, cx);
            }
            if this.pane().path.as_ref().is_some_and(gone) {
                this.pane_mut().path = None;
                this.new_note(String::new(), cx);
            }
        });
        self.files_changed(cx);
    }

    /// « Undo » of the trash: `from` (in the trash) goes back to `to`, in its folder, which is made again if it is gone. The
    /// watcher finds it; nothing is overwritten (`vault::rename` refuses a name that is taken).
    pub(super) fn put_back(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        if self.is_merged(from) {
            return self.undo_merge(cx);
        }
        let made = to.parent().map_or(Ok(()), std::fs::create_dir_all);
        match made.and_then(|()| vault::rename(from, to)) {
            Ok(()) => {
                crate::views::sheet::move_tables(from, to);
                self.say(
                    Tone::Done,
                    format!(
                        "{} {}",
                        tr("Put back:", "Remis en place :"),
                        quoted(to.file_name().unwrap_or_default().to_string_lossy())
                    ),
                    cx,
                );
                self.touched(to);
                self.files_changed(cx);
            }
            Err(e) => self.fail(tr("Not put back", "Remise en place impossible"), to, e, cx),
        }
    }

    /// After a move or a deletion: config, completion and graph up to date.
    pub(super) fn files_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = &self.vault {
            config::save_config(root, &self.recent);
        }
        self.calm();
        self.index_changed(cx);
        cx.notify();
    }
}
