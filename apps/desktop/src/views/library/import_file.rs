//! The first page of an import: how to get the file, and which one it is.

use gpui::{Context, Div, Window, div, prelude::*};
use logic::lang::tr;

use super::{
    dialog::{button, labelled},
    import::{Import, ImportEvent},
    parts::aside,
};

impl Import {
    fn files(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let hint = if self.zotero { "zotero-export.json" } else { "references.bib" };
        let name = tr("File, in your vault", "Fichier, dans votre coffre");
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
            .children(self.none.then(|| self.no_file(cx)))
    }

    /// The vault has nothing to offer: what is looked for, and where to put it.
    fn no_file(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let none = if self.zotero {
            tr(
                "There is no JSON file in this vault yet. Save the export in the vault's folder, and it is listed here.",
                "Il n'y a pas encore de fichier JSON dans ce coffre. Enregistrez l'export dans le dossier du coffre : il paraîtra ici.",
            )
        } else {
            tr(
                "There is no CSL-JSON, BibTeX, BibLaTeX or RIS file in this vault yet. Put one in the vault's folder, and it is listed here.",
                "Il n'y a pas encore de fichier CSL-JSON, BibTeX, BibLaTeX ou RIS dans ce coffre. Mettez-en un dans le dossier du coffre : il paraîtra ici.",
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
                "In Zotero, choose File, then Export Library, with the format Better BibTeX JSON, and save the file in your vault. Nothing changes in Zotero.",
                "Dans Zotero, choisissez Fichier, puis Exporter la bibliothèque, au format Better BibTeX JSON, et enregistrez le fichier dans votre coffre. Rien ne change dans Zotero.",
            )
        } else {
            tr(
                "Put a CSL-JSON, BibTeX, BibLaTeX or RIS file in your vault. What you have already is found by citekey, DOI, ISBN or title, and completed.",
                "Mettez un fichier CSL-JSON, BibTeX, BibLaTeX ou RIS dans votre coffre. Ce que vous avez déjà est retrouvé par clé, DOI, ISBN ou titre, et complété.",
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
            .child(self.files(window, cx))
            .child(self.rules_page(cx))
    }
}
