use super::*;
use std::rc::Rc;

#[derive(Default)]
pub(super) struct PropertyNames {
    pub(super) names: Rc<Vec<String>>,
    asked: Option<u64>,
    task: Option<Task<()>>,
}

impl Shell {
    pub(super) fn place_note(&mut self, cx: &mut Context<Self>) {
        let path = match (&self.pane().path, &self.vault) {
            (Some(path), Some(root)) => path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/"),
            _ => tr("New note", "Nouvelle note").to_string(),
        };
        let place = editor::Place { path: path.into(), names: self.properties.names.clone() };
        self.pane().editor.update(cx, |editor, cx| editor.set_place(place, cx));
    }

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

    pub(super) fn keep_card(&mut self, cx: &mut Context<Self>) {
        self.keep_cell(cx);
        self.keep_field(cx);
        if self.pane().editor.update(cx, |editor, cx| editor.keep_card(cx)) {
            self.pane_mut().dirty = true;
        }
    }

    pub(super) fn add_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_text(cx) {
            self.pane().editor.clone().update(cx, |editor, cx| editor.add_property(window, cx));
        } else if self.vault.is_some() {
            self.say(Tone::Info, tr("Open a note first", "Ouvrez d'abord une note"), cx);
        }
    }

    pub(super) fn toggle_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_text(cx) {
            self.pane().editor.clone().update(cx, |editor, cx| editor.toggle_properties(window, cx));
        } else if self.vault.is_some() {
            self.say(Tone::Info, tr("Open a note first", "Ouvrez d'abord une note"), cx);
        }
    }

    fn shows_text(&self, cx: &App) -> bool {
        self.vault.is_some() && self.pane().shows_note() && self.pane().file().is_none() && !self.board_shown(cx)
    }
}
