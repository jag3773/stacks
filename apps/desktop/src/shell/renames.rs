//! Files that change name, and headings that change words: the links of the other notes follow, off the UI
//! thread, through the index (`Index::rename_and_relink`, `Index::follow_heading`). And when a title or a
//! heading being typed counts as one: once the caret has left it, not at each save.

use super::*;
use host::VaultIndex;
use indexing::Look;
use store::{StoreError, relink::Relinked};

/// A file to rename or a heading to follow, or both.
#[derive(Clone, Default)]
pub(super) struct Change {
    /// The file or folder, as it is called now.
    pub(super) path: PathBuf,
    /// The heading of this note that was renamed: its old words and its new ones.
    pub(super) heading: Option<(String, String)>,
    /// Its new name.
    pub(super) to: Option<PathBuf>,
    /// The first line of the note follows its new name, if it was the old one.
    pub(super) retitle: bool,
    /// What to say if the file could not be renamed.
    pub(super) what: &'static str,
}

/// Does it. `waiting`: what the index has not looked at yet, which it must know first.
pub(super) fn carry_out(shared: &VaultIndex, change: &Change, waiting: &Look) -> Result<Relinked, StoreError> {
    let vault = shared.vault();
    let inside = |path: &Path| vault.relative(path).ok_or(StoreError::Outside(store::VaultPath::root()));
    let path = inside(&change.path)?;
    // Another copy of the app, or the agent server, may be renaming in this vault.
    shared.renaming(|index| {
        if waiting.all {
            index.refresh()?;
        } else {
            index.apply(&waiting.paths.iter().filter_map(|path| vault.relative(path)).collect::<Vec<_>>())?;
        }
        let _held = shared.hold();
        let mut done = match &change.heading {
            Some((was, now)) => index.follow_heading(&path, was, now)?,
            None => Relinked::default(),
        };
        let Some(to) = &change.to else { return Ok(done) };
        let new = inside(to)?;
        let more = index.rename_and_relink(&path, &new)?;
        done.rewritten.extend(more.rewritten);
        done.failed.extend(more.failed);
        if change.retitle {
            if let Err(e) = vault::retitle(to, &vault::stem(&change.path), &vault::stem(to)) {
                done.failed.push((new.clone(), StoreError::Io(new.clone(), e)));
            }
            index.apply(&[new])?;
        }
        Ok(done)
    })
}

/// The caret is on a heading or on the line that gives the note its title: it is still being written.
fn in_heading(text: &str, caret: usize) -> bool {
    let start = text[..caret].rfind('\n').map_or(0, |at| at + 1);
    let line = text[start..].lines().next().unwrap_or_default();
    let body = markdown::front_matter(text);
    line.trim_start().starts_with('#') || (start >= body && text[body..start.max(body)].trim().is_empty())
}

impl Shell {
    /// Has the change made in the background, the links of the other notes with it.
    pub(super) fn carry(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return self.carry_alone(change, cx) };
        self.moving.extend(change.to.clone().map(|to| (change.path.clone(), to)));
        let waiting = Look { paths: self.indexing.look.paths.clone(), all: self.indexing.look.all, ..Look::default() };
        cx.spawn(async move |this, cx| {
            let work = change.clone();
            let done = cx.background_executor().spawn(async move { carry_out(&index, &work, &waiting) }).await;
            this.update(cx, |this, cx| this.carried(change, done, cx)).ok();
        })
        .detach();
    }

    /// The same before the window closes: nothing comes after to finish it.
    // ponytail: on the UI thread, once, for the note whose title was being typed; the window is going away. If
    // another copy of the app is renaming, it waits for it, ten seconds at most.
    fn carry_now(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone().filter(|_| !self.scanning) else {
            return self.carry_alone(change, cx);
        };
        let waiting = std::mem::take(&mut self.indexing.look);
        let done = carry_out(&index, &change, &waiting);
        self.carried(change, done, cx);
    }

    /// Without an index, the file changes name and the links stay as they are.
    fn carry_alone(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(to) = change.to.clone() else { return };
        let done = vault::rename(&change.path, &to).map(|()| Relinked::default());
        self.carried(change, done.map_err(|e| StoreError::Io(store::VaultPath::root(), e)), cx);
    }

    fn carried(&mut self, change: Change, done: Result<Relinked, StoreError>, cx: &mut Context<Self>) {
        self.moving.retain(|(from, _)| *from != change.path);
        let done = match done {
            Ok(done) => done,
            Err(e) => {
                let name = change.path.file_name().unwrap_or_default().to_string_lossy();
                let what = if change.to.is_some() {
                    change.what
                } else {
                    tr("The links to this heading were not updated", "Les liens vers ce titre n'ont pas été mis à jour")
                };
                return self.say(
                    Tone::Failed,
                    logic::lang::colon(format!("{what} {}", logic::lang::quoted(name)), e.why()),
                    cx,
                );
            }
        };
        if let Some(to) = &change.to {
            self.relocate(&change.path, to, change.retitle, cx);
            self.nav.reveal(to);
        }
        // A note that could not be rewritten keeps its old links: say which, the others went on.
        for (path, e) in done.failed {
            let what = tr("Links not updated in", "Liens non mis à jour dans");
            self.say(
                Tone::Failed,
                logic::lang::colon(format!("{what} {}", logic::lang::quoted(path.stem())), e.why()),
                cx,
            );
        }
        if let Some(index) = &self.indexing.index {
            let rewritten: Vec<PathBuf> = done.rewritten.iter().map(|path| index.vault().absolute(path)).collect();
            rewritten.iter().for_each(|path| self.touched(path));
        }
        self.reread_panes(cx);
        for pane in &self.panes {
            pane.editor.update(cx, |e, cx| e.refresh_embeds(cx));
        }
        cx.notify();
    }

    /// Where the file called `path` here is right now: a rename may be under way (`VaultIndex::hold`), the app's or
    /// one of a job of the library.
    pub(super) fn whereabouts(&self, path: &Path) -> PathBuf {
        let gone = |(from, to): &&(PathBuf, PathBuf)| path.starts_with(from) && !from.exists() && to.exists();
        match self.moving.iter().find(gone) {
            Some((from, to)) if path != from => to.join(path.strip_prefix(from).unwrap_or(path)),
            Some((_, to)) => to.clone(),
            None => self.moved_by_library(path).unwrap_or_else(|| path.to_path_buf()),
        }
    }

    /// The shown tabs whose title or heading is no longer being typed: what follows from it is done.
    pub(super) fn settle_titles(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.keep_hidden_fields(cx);
        for tab in self.groups.iter().map(|group| group.shown).collect::<Vec<_>>() {
            let pane = &self.panes[tab];
            if !pane.unsettled || pane.dirty {
                continue;
            }
            let editor = pane.editor.read(cx);
            if !(pane.editor.focus_handle(cx).is_focused(window) && in_heading(editor.text(), editor.position())) {
                self.in_pane(tab, |this| this.settle_title(false, cx));
            }
        }
    }

    /// The title and headings of the note are as they will be: the links to a renamed heading follow, and the
    /// file its title, if the setting says so and it did until now. `closing`: before anything else happens.
    pub(super) fn settle_title(&mut self, closing: bool, cx: &mut Context<Self>) {
        let pane = self.pane();
        if !pane.unsettled || pane.dirty {
            return;
        }
        let Some(path) = pane.path.clone() else { return };
        let text = pane.editor.read(cx).text().to_string();
        let title = vault::title_of(&text);
        let heading = embed::renamed_heading(&pane.followed, &text);
        let follows = pane.synced && self.prefs.rename == "on";
        let to = vault::title_rename(&path, &title, follows).filter(|to| !vault::taken_by_other(&path, to));
        let pane = self.pane_mut();
        pane.synced = to.is_some() || vault::stem(&path) == title;
        (pane.unsettled, pane.followed) = (false, text);
        if heading.is_none() && to.is_none() {
            return;
        }
        let what = tr("Not renamed", "Renommage impossible");
        let change = Change { path, heading, to, what, ..Change::default() };
        if closing { self.carry_now(change, cx) } else { self.carry(change, cx) }
    }
}

#[cfg(test)]
mod tests {
    use super::in_heading;

    #[test]
    fn a_heading_is_being_typed_while_the_caret_is_on_its_line() {
        let text = "---\ntags: a\n---\n\nTitle\ntext\n## Part\nmore";
        let at = |word: &str| text.find(word).unwrap() + 1;
        for typed in ["Title", "Part"] {
            assert!(in_heading(text, at(typed)), "{typed}");
        }
        for typed in ["tags", "text", "more"] {
            assert!(!in_heading(text, at(typed)), "{typed}");
        }
        assert!(in_heading("", 0) && in_heading("# A", 3) && !in_heading("# A\n", 4));
    }
}
