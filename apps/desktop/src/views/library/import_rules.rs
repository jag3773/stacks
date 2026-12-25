//! The choices of an import: what the collections, the tags and the statuses become, and what is written.

use ::library::settings::{CollectionRule, ImportChoices};
use gpui::{Context, Div, SharedString, Stateful, div, prelude::*};
use logic::lang::tr;

use super::{dialog::label, import::Import};
use crate::ui::{
    keys::context,
    widgets::{choice, switch},
};

/// Something that a switch turns on and off.
type Flag = fn(&mut ImportChoices) -> &mut bool;
/// One of the two statuses an import gives.
type Status = fn(&mut ImportChoices) -> &mut String;

impl Import {
    /// One of several, reached with Tab.
    fn pill(
        &self,
        id: String,
        name: impl Into<SharedString>,
        on: bool,
        act: impl Fn(&mut Import, &mut Context<Import>) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        choice(SharedString::from(id.clone()), name, on, t)
            .debug_selector(move || id)
            .tab_index(0)
            .key_context(context::BUTTON)
            .focus(move |s| s.border_color(t.accent))
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, _, cx| {
                act(this, cx);
                this.changed(cx);
            }))
    }

    fn switched(
        &self,
        id: &'static str,
        name: &'static str,
        about: &'static str,
        flag: Flag,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let on = *flag(&mut self.choices.clone());
        let knob = switch(id, on, t)
            .debug_selector(move || id.into())
            .tab_index(0)
            .key_context(context::BUTTON)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus(move |s| s.border_color(t.text))
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, _, cx| {
                let flag = flag(&mut this.choices);
                *flag = !*flag;
                this.changed(cx);
            }));
        let words =
            div().flex_1().min_w_0().child(name).child(div().text_size(t.font_small()).text_color(t.soft).child(about));
        div().flex().items_center().gap(t.px(12.)).child(words).child(knob)
    }

    fn status(&self, id: &'static str, name: &'static str, of: Status, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let now = of(&mut self.choices.clone()).clone();
        let none = [(String::new(), tr("None", "Aucun").to_string())];
        let all = none.into_iter().chain(self.statuses.iter().map(|status| (status.clone(), status.clone())));
        let pills: Vec<_> = all
            .enumerate()
            .map(|(at, (value, said))| {
                let on = value == now;
                self.pill(format!("{id}-{at}"), said, on, move |this, _| *of(&mut this.choices) = value.clone(), cx)
            })
            .collect();
        let pills = div().flex().flex_wrap().gap(t.px(6.)).children(pills);
        div().flex().flex_col().gap(t.px(6.)).child(label(name, t)).child(pills)
    }

    /// The collections of the file, each with its rule: a click on it shows the others.
    fn collection_rules(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let group = div().flex().flex_col().gap(t.px(6.)).child(label(tr("Collections", "Collections"), t));
        if self.collections.is_empty() {
            let say = tr(
                "Read the file to choose what each one becomes",
                "Lire le fichier pour choisir ce que chacune devient",
            );
            let read = choice("import-read", say, false, t)
                .debug_selector(|| "import-read".into())
                .tab_index(0)
                .key_context(context::BUTTON)
                .focus(move |s| s.border_color(t.accent))
                .on_click(cx.listener(|this, _, _, cx| this.read(true, cx)));
            return group.child(div().flex().child(read));
        }
        let mut rules = vec![CollectionRule::Collection, CollectionRule::Drop];
        rules.extend(self.statuses.iter().map(|status| CollectionRule::Status { status: status.clone() }));
        let rows: Vec<_> = self
            .collections
            .iter()
            .enumerate()
            .map(|(at, name)| {
                let now = self.choices.collections.get(name).cloned().unwrap_or(CollectionRule::Collection);
                let opened = self.opened == Some(at);
                let toggle = choice(("import-collection", at), said(&now), false, t)
                    .debug_selector(move || format!("import-collection-{at}"))
                    .tab_index(0)
                    .key_context(context::BUTTON)
                    .focus(move |s| s.border_color(t.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.opened = if this.opened == Some(at) { None } else { Some(at) };
                        cx.notify();
                    }));
                let line = div()
                    .flex()
                    .items_center()
                    .gap(t.px(10.))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .child(toggle);
                let others = opened.then(|| {
                    let pills: Vec<_> = rules
                        .iter()
                        .enumerate()
                        .map(|(nth, rule)| {
                            let (name, chosen) = (name.clone(), rule.clone());
                            let act = move |this: &mut Import, _: &mut Context<Import>| {
                                this.choices.collections.insert(name.clone(), chosen.clone());
                                this.opened = None;
                            };
                            self.pill(format!("import-rule-{nth}"), said(rule), *rule == now, act, cx)
                        })
                        .collect();
                    div().flex().flex_wrap().gap(t.px(6.)).children(pills)
                });
                div().flex().flex_col().gap(t.px(6.)).child(line).children(others)
            })
            .collect();
        group.children(rows)
    }

    pub(super) fn rules_page(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let wins = match self.zotero {
            true => tr("Zotero's values win", "Les valeurs de Zotero l'emportent"),
            false => tr("The file's values win", "Les valeurs du fichier l'emportent"),
        };
        let automatic = self.zotero.then(|| {
            self.switched(
                "import-automatic",
                tr("Keep automatic tags", "Garder les étiquettes automatiques"),
                tr(
                    "Those Zotero took from catalogs, not only yours.",
                    "Celles que Zotero a prises des catalogues, pas seulement les vôtres.",
                ),
                |choices| &mut choices.automatic_tags,
                cx,
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(t.px(16.))
            .when(self.zotero, |d| d.child(self.collection_rules(cx)))
            .child(self.rules.clone())
            .child(div().text_size(t.font_small()).text_color(t.soft).child(tr(
                "“Reviewed-in-* = status: processed”: a * stands for the end of a tag. The other tags stay tags.",
                "« Reviewed-in-* = status: processed » : une * remplace la fin d'une étiquette. Les autres étiquettes le restent.",
            )))
            .children(automatic)
            .child(self.status(
                "import-annotated",
                tr("Status of the notes that have highlights", "Statut des notes qui ont des surlignages"),
                |choices| &mut choices.annotated_status,
                cx,
            ))
            .child(self.status(
                "import-fallback",
                tr("Status of the others, when no rule gives one", "Statut des autres, si aucune règle n'en donne"),
                |choices| &mut choices.fallback_status,
                cx,
            ))
            .child(self.switched(
                "import-create",
                tr("Create the missing notes", "Créer les notes qui manquent"),
                tr("With the title, the abstract and the notes of the reference.", "Avec le titre, le résumé et les notes de la référence."),
                |choices| &mut choices.create_missing,
                cx,
            ))
            .child(self.switched(
                "import-rename",
                tr("Rename notes to their current citekeys", "Renommer les notes selon leur clé actuelle"),
                tr("Their links follow. Off: the report lists them.", "Leurs liens suivent. Sinon, le compte rendu les liste."),
                |choices| &mut choices.rename_to_current_keys,
                cx,
            ))
            .child(self.switched(
                "import-wins",
                wins,
                tr("They replace those of your notes. Off: only empty properties are filled.", "Elles remplacent celles de vos notes. Sinon, seules les propriétés vides sont remplies."),
                |choices| &mut choices.zotero_wins,
                cx,
            ))
    }
}

fn said(rule: &CollectionRule) -> String {
    match rule {
        CollectionRule::Collection => tr("Keep as a collection", "Garder comme collection").into(),
        CollectionRule::Drop => tr("Drop", "Laisser de côté").into(),
        CollectionRule::Status { status } => format!("{} {status}", tr("Status:", "Statut :")),
    }
}
