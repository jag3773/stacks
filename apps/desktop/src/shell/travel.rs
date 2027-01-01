use super::*;

impl Shell {
    pub(super) fn shown(&self) -> Option<Shown> {
        if self.pane().health().is_some() {
            return None;
        }
        match (self.pane().listing(), self.pane().file_path(), &self.pane().path) {
            (Some(listing), ..) => Some(Shown::List(listing.of().to_path_buf())),
            (None, Some(file), _) => Some(Shown::File(file.clone())),
            (None, None, Some(note)) => Some(Shown::Note(note.clone())),
            (None, None, None) => None,
        }
    }

    pub(super) fn mark_place(&mut self, cx: &App) {
        let Some(shown) = self.history.current().map(|entry| entry.shown.clone()) else { return };
        let place = match &shown {
            Shown::Note(path) if self.pane().path.as_ref() == Some(path) => {
                let (at, scroll) = self.pane().editor.read(cx).view();
                Place { at: (at, 0), scroll: (0., scroll) }
            }
            Shown::File(path) => match self.pane().sheet().filter(|_| self.pane().file_path() == Some(path)) {
                Some(sheet) => {
                    let (at, scroll) = sheet.read(cx).whereabouts();
                    Place { at, scroll }
                }
                None => return,
            },
            _ => return,
        };
        self.history.mark(&shown, place);
    }

    pub(super) fn track(&mut self, cx: &App) {
        if self.pane().peek {
            return;
        }
        let Some(shown) = self.shown() else { return };
        if self.history.current().is_none_or(|entry| entry.shown != shown) {
            self.mark_place(cx);
            self.history.visit(shown);
        }
    }

    pub(super) fn travel(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_place(cx);
        let mut stay =
            !forward && self.history.current().is_some_and(|entry| Some(&entry.shown) != self.shown().as_ref());
        loop {
            let entry = match (std::mem::take(&mut stay), forward) {
                (true, _) => self.history.current().cloned(),
                (false, true) => self.history.forward(),
                (false, false) => self.history.back(),
            };
            let Some(entry) = entry else { break };
            if Some(&entry.shown) == self.shown().as_ref() {
                break;
            }
            let there = match &entry.shown {
                Shown::List(of) => nav::tag_of(of).is_some() || of.is_dir(),
                Shown::Note(path) | Shown::File(path) => path.is_file(),
            };
            if there {
                self.show(entry, window, cx);
                break;
            }
            self.history.remove(entry.shown.path());
            stay = !forward;
        }
        cx.notify();
    }

    pub(super) fn show(&mut self, entry: history::Entry, window: &mut Window, cx: &mut Context<Self>) {
        self.pane_mut().peek = false;
        if let Shown::Note(path) | Shown::File(path) = &entry.shown
            && self.pane_showing(path).is_none()
        {
            self.fresh_tab(window, cx);
        }
        self.nav.give_note_room();
        match entry.shown {
            Shown::List(of) => self.open_listing(of, window, cx),
            Shown::Note(path) => {
                if self.load_note(&path, cx) {
                    self.pane_mut().preview = false;
                    self.pane()
                        .editor
                        .update(cx, |editor, cx| editor.set_view(entry.place.at.0, entry.place.scroll.1, cx));
                }
                window.focus(&self.pane().editor.focus_handle(cx), cx);
            }
            Shown::File(path) => {
                self.load_note(&path, cx);
                if let Some(sheet) = self.shown_sheet() {
                    sheet.update(cx, |sheet, cx| sheet.set_view(entry.place.at, entry.place.scroll, cx));
                    window.focus(&sheet.focus_handle(cx), cx);
                } else if let Some(list) = self.pane().list_view() {
                    window.focus(&list.focus_handle(cx), cx);
                }
            }
        }
    }
}
