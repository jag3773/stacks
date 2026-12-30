//! The first page of an import: how to get the file, and which one it is.

use std::path::{Path, PathBuf};

use gpui::{Context, Div, Window, div, prelude::*};
use logic::lang::tr;

use super::{
    dialog::{button, labelled},
    import::{Import, ImportEvent},
    parts::aside,
};

impl Import {
    /// A file that is not in the vault. Another one is chosen, or a name typed, to leave it.
    pub fn choose_outside(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        self.choose("", cx);
        self.outside = Some(file);
    }

    pub fn outside(&self) -> Option<&Path> {
        self.outside.as_deref()
    }

    /// A file is named, one way or the other.
    pub(super) fn has_file(&self, cx: &gpui::App) -> bool {
        self.outside.is_some() || !self.typed(cx).is_empty()
    }

    fn files(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let hint = if self.zotero { "zotero-export.json" } else { "references.bib" };
        let name = tr("Or a file of your vault, by its name", "Ou un fichier de votre coffre, par son nom");
        let offered: Vec<String> = self.offered(cx).into_iter().cloned().collect();
        let rows = offered.into_iter().enumerate().map(|(at, file)| {
            let (on, chosen) = (at == self.at, file.clone());
            div()
                .id(("import-file", at))
                .debug_selector(move || format!("import-file-{at}"))
                .px(t.px(10.))
                .py(t.px(5.))
                .rounded(t.small())
                .truncate()
                .cursor_pointer()
                .when(on, |d| d.bg(t.pill_tint()))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, _, cx| this.choose(&chosen, cx)))
                .child(file)
        });
        let rows: Vec<_> = rows.collect();
        div()
            .flex()
            .flex_col()
            .gap(t.px(4.))
            .child(labelled("import-field", name, hint, &self.file, t, window, cx))
            .children(rows)
            .children((self.none && self.outside.is_none()).then(|| self.no_file(cx)))
    }

    /// The button to the system's own dialog, and the file that was chosen there.
    fn elsewhere(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let choose = button("import-choose", tr("Choose a file…", "Choisir un fichier…"), false, false, t)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::Choose)));
        let chosen = self.outside.as_ref().map(|file| {
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let folder = file.parent().map(store::vault::shown).unwrap_or_default();
            div()
                .debug_selector(|| "import-chosen".into())
                .flex_1()
                .min_w(t.px(160.))
                .flex()
                .flex_col()
                .child(div().truncate().child(name))
                .child(aside(folder, t).truncate())
        });
        div().flex().flex_wrap().items_center().gap(t.px(10.)).child(choose).children(chosen)
    }

    /// The vault has nothing to offer: what is looked for, and where one may be put.
    fn no_file(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let none = if self.zotero {
            tr(
                "There is no JSON file in this vault. One that you save in the vault's folder is listed here.",
                "Il n'y a pas de fichier JSON dans ce coffre. Un export enregistré dans le dossier du coffre paraît ici.",
            )
        } else {
            tr(
                "There is no CSL-JSON, BibTeX, BibLaTeX or RIS file in this vault. One that you put in the vault's folder is listed here.",
                "Il n'y a pas de fichier CSL-JSON, BibTeX, BibLaTeX ou RIS dans ce coffre. Un fichier mis dans le dossier du coffre paraît ici.",
            )
        };
        let show = tr("Show the vault's folder", "Afficher le dossier du coffre");
        let show = button("import-show-vault", show, false, false, t)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::ShowVault)));
        div()
            .debug_selector(|| "import-none".into())
            .flex()
            .flex_col()
            .items_start()
            .gap(t.px(8.))
            .child(aside(none, t))
            .child(show)
    }

    pub(super) fn choices_page(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let what = if self.zotero {
            tr(
                "In Zotero, choose File, then Export Library, with the format Better BibTeX JSON. Then choose the file you saved. It is only read, and nothing changes in Zotero.",
                "Dans Zotero, choisissez Fichier, puis Exporter la bibliothèque, au format Better BibTeX JSON. Choisissez ensuite le fichier enregistré. Il est seulement lu, et rien ne change dans Zotero.",
            )
        } else {
            tr(
                "Choose a CSL-JSON, BibTeX, BibLaTeX or RIS file, in your downloads or anywhere else. It is only read. What you have already is found by citekey, DOI, ISBN or title, and completed.",
                "Choisissez un fichier CSL-JSON, BibTeX, BibLaTeX ou RIS, dans vos téléchargements ou ailleurs. Il est seulement lu. Ce que vous avez déjà est retrouvé par clé, DOI, ISBN ou titre, et complété.",
            )
        };
        let other = match self.zotero {
            true => tr("Import a bibliography file instead", "Importer plutôt un fichier de bibliographie"),
            false => tr("Import from Zotero instead", "Importer plutôt depuis Zotero"),
        };
        let other = button("import-other", other, false, false, t)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::Other)));
        div()
            .flex()
            .flex_col()
            .gap(t.px(16.))
            .child(div().text_color(t.soft).child(what))
            .child(div().flex().child(other))
            .child(self.elsewhere(cx))
            .child(self.files(window, cx))
            .child(self.rules_page(cx))
    }
}
