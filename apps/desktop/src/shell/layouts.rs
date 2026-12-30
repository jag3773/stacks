//! Named layouts: the panel, panes and tabs of the window, kept under a name and brought back (`logic::layouts`).
//! Each vault has its own.

use super::*;
use logic::{
    layouts::{self, Named},
    vaults::Session,
};

impl Shell {
    fn layouts_file(&self) -> Option<config::File> {
        self.known_vault().map(|vault| config::File::Layouts(vault.id))
    }

    pub(super) fn layouts(&self) -> Vec<Named> {
        self.layouts_file().map(|file| layouts::read(&config::load(file))).unwrap_or_default()
    }

    fn save_layouts(&mut self, list: &[Named], cx: &mut Context<Self>) {
        if let Some(file) = self.layouts_file() {
            self.keep(file, &layouts::write(list), cx);
        }
    }

    /// Asks for a name, then keeps under it what the window shows. A name already used takes the new layout.
    pub(super) fn save_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        let label = tr("Name of the layout", "Nom de la disposition");
        self.ask_text(label, None, window, cx, |this, name, _, cx| {
            this.flush(cx);
            let session = Session { panel: this.nav.line(), recent: Vec::new(), panes: this.panes_state() };
            let mut list = this.layouts();
            let said = match layouts::keep(&mut list, &name, session) {
                true => tr("Layout replaced:", "Disposition remplacée :"),
                false => tr("Layout saved:", "Disposition enregistrée :"),
            };
            this.say(Tone::Done, format!("{said} {name}"), cx);
            this.save_layouts(&list, cx);
        });
    }

    /// The layouts of the vault in the palette, the last row to save the one on screen.
    pub(super) fn open_layouts(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        let list = self.layouts();
        let count =
            |n: usize, one: &str, more: &str| format!("{} {}", logic::lang::number(n), if n < 2 { one } else { more });
        let mut entries: Vec<Entry> = list
            .iter()
            .map(|named| {
                let (panes, tabs) = layouts::size(&named.session);
                let (panes, tabs) = (
                    count(panes, tr("pane", "volet"), tr("panes", "volets")),
                    count(tabs, tr("tab", "onglet"), tr("tabs", "onglets")),
                );
                Entry { name: named.name.clone(), said: format!("{panes} · {tabs}"), ..Entry::default() }
            })
            .collect();
        entries.push(Entry {
            name: tr("Save this layout…", "Enregistrer cette disposition…").into(),
            said: tr("the panel, panes and tabs on screen", "le panneau, les volets et les onglets affichés").into(),
            ..Entry::default()
        });
        let label = tr("Switch to the layout…", "Passer à la disposition…");
        let theme = self.theme;
        let palette =
            cx.new(|cx| Palette::choose_entries(label, entries, at, Some(tr("delete", "supprimer")), theme, cx));
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            let chosen = palette.read(cx).chosen();
            match event {
                PaletteEvent::Preview(_) => return,
                PaletteEvent::Remove(at) => return this.edit_layouts(*at, None, window, cx),
                PaletteEvent::Shift(at, up) => return this.edit_layouts(*at, Some(*up), window, cx),
                _ => {}
            }
            this.palette = None;
            this.focus_pane(this.active, window, cx);
            if let (PaletteEvent::Submit(_), Some(at)) = (event, chosen) {
                match list.get(at) {
                    Some(named) => this.apply_layout(named, window, cx),
                    None => this.save_layout(window, cx),
                }
            }
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    /// Takes the layout off the list, or moves it one place up or down; the list shows again.
    fn edit_layouts(&mut self, at: usize, up: Option<bool>, window: &mut Window, cx: &mut Context<Self>) {
        let mut list = self.layouts();
        if at >= list.len() {
            return;
        }
        let to = match up {
            None => {
                let gone = list.remove(at).name;
                self.say(Tone::Done, format!("{} {gone}", tr("Layout deleted:", "Disposition supprimée :")), cx);
                at.min(list.len().saturating_sub(1))
            }
            Some(up) => {
                let to = if up { at.saturating_sub(1) } else { (at + 1).min(list.len() - 1) };
                list.swap(at, to);
                to
            }
        };
        self.save_layouts(&list, cx);
        self.palette = None;
        self.open_layouts(to, window, cx);
    }

    /// The window takes this layout. The tabs open now are saved and closed first; if one cannot be saved, nothing
    /// changes but the tabs already closed.
    fn apply_layout(&mut self, named: &Named, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        if !self.may_close_window(window, cx) {
            return;
        }
        self.close_all_files(window, cx);
        if self.panes.len() != 1 || self.pane().dirty {
            return;
        }
        let recent = self.recent.clone();
        if !named.session.panel.is_empty() {
            self.nav.restore(&named.session.panel);
            self.settle_nav(window, cx);
        }
        let (tree, saved) = read_panes(&named.session.panes);
        self.restore_panes(tree, saved, true, &root, window, cx);
        // Bringing tabs back is not opening their notes.
        self.recent = recent;
        self.focus_pane(self.active, window, cx);
        cx.notify();
    }

    /// The layouts follow a file or a folder that moved.
    pub(super) fn move_layouts(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let list = self.layouts();
        let moved = layouts::moved(list.clone(), from, to);
        if moved != list {
            self.save_layouts(&moved, cx);
        }
    }
}
