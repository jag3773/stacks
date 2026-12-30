//! The properties of the notes, from the window's side: where each note is, the names other notes use, the two
//! commands.

use super::*;
use std::rc::Rc;

/// The names of the properties of the vault, for the state of the index they were read in.
#[derive(Default)]
pub(super) struct PropertyNames {
    pub(super) names: Rc<Vec<String>>,
    asked: Option<u64>,
    task: Option<Task<()>>,
}

impl Shell {
    /// Tells the note of the active pane (`in_pane`) that it is one of the vault's: its front matter is a card.
    pub(super) fn place_note(&mut self, cx: &mut Context<Self>) {
        let path = match (&self.pane().path, &self.vault) {
            (Some(path), Some(root)) => path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/"),
            _ => tr("New note", "Nouvelle note").to_string(),
        };
        let place = editor::Place { path: path.into(), names: self.properties.names.clone() };
        self.pane().editor.update(cx, |editor, cx| editor.set_place(place, cx));
    }

    /// Reads the names again when the index changed, off the UI thread.
    pub(super) fn load_property_names(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return };
        if self.properties.asked == Some(self.indexing.state) {
            return;
        }
        self.properties.asked = Some(self.indexing.state);
        self.properties.task = Some(cx.spawn(async move |this, cx| {
            let names = cx.background_executor().spawn(async move { index.read(|index| index.property_names()) }).await;
            this.update(cx, |this, cx| {
                if *this.properties.names != names {
                    this.properties.names = Rc::new(names);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// What is being typed in the card of the pane's note joins it, before the note is left or closed; so does what
    /// is typed in its board, or in a cell of the list shown over it.
    pub(super) fn keep_card(&mut self, cx: &mut Context<Self>) {
        self.keep_cell(cx);
        self.keep_field(cx);
        if self.pane().editor.update(cx, |editor, cx| editor.keep_card(cx)) {
            self.pane_mut().dirty = true;
        }
    }

    /// Adds a property to the note shown.
    pub(super) fn add_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_text(cx) {
            self.pane().editor.clone().update(cx, |editor, cx| editor.add_property(window, cx));
        } else if self.vault.is_some() {
            self.say(Tone::Info, tr("Open a note first", "Ouvrez d'abord une note"), cx);
        }
    }

    /// The card of the note shown, or its YAML.
    pub(super) fn toggle_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_text(cx) {
            self.pane().editor.clone().update(cx, |editor, cx| editor.toggle_properties(window, cx));
        } else if self.vault.is_some() {
            self.say(Tone::Info, tr("Open a note first", "Ouvrez d'abord une note"), cx);
        }
    }

    /// The pane shows the text of a note: not its board, a file, a list or a tool.
    fn shows_text(&self, cx: &App) -> bool {
        self.vault.is_some() && self.pane().shows_note() && self.pane().file().is_none() && !self.board_shown(cx)
    }
}
