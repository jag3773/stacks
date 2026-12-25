//! The two pages of « Insert citation »: the sources found with those picked, and the page of each.

use gpui::{Context, Focusable, Modifiers, Window, div, prelude::*};
use logic::lang::tr;

use super::{cite_suggest::Cite, dialog::labelled};
use crate::ui::{keys::context, widgets::field_frame};

impl Cite {
    pub(super) fn pages_page(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let help = tr(
            "Optional. A number is a page: 12 or 12-14. Or write the label: chap. 3, sec. 2.",
            "Facultatif. Un nombre est une page : 12 ou 12-14. Ou écrivez le repère : chap. 3, sec. 2.",
        );
        let pages = self.picked.iter().zip(&self.pages).enumerate().map(|(at, (source, page))| {
            let name = format!("{} · {}", tr("Page", "Page"), source.label());
            div().id(("cite-page", at)).child(labelled("cite-page", name, "12", page, t, window, cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .children(pages)
            .child(div().text_size(t.font_small()).text_color(t.soft).child(help))
    }

    pub(super) fn list(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let picked = self.picked.iter().enumerate().map(|(at, source)| {
            div()
                .id(("cite-picked", at))
                .debug_selector(move || format!("cite-picked-{at}"))
                .px(t.px(10.))
                .py(t.px(4.))
                .max_w_full()
                .truncate()
                .rounded(t.small())
                .border_1()
                .border_color(t.border)
                .bg(t.pill_tint())
                .cursor_pointer()
                .tab_index(0)
                .key_context(context::BUTTON)
                .focus(|s| s.border_color(t.accent))
                .child(format!("{} ×", source.detail_or_key()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.picked.remove(at);
                    window.focus(&this.search.focus_handle(cx), cx);
                    cx.notify();
                }))
        });
        let aims = self.aims(cx);
        let rows = self.found.iter().enumerate().map(|(at, source)| {
            let on = aims && at == self.at;
            let about = [&source.authors, &source.year, &source.key].into_iter().filter(|part| !part.is_empty());
            let about = about.map(String::as_str).collect::<Vec<_>>().join(" · ");
            div()
                .id(("cite-source", at))
                .debug_selector(move || format!("cite-source-{at}"))
                .px(t.px(10.))
                .py(t.px(6.))
                .flex()
                .flex_col()
                .rounded(t.small())
                .cursor_pointer()
                .when(on, |d| d.bg(t.pill_tint()))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(div().truncate().child(source.label().to_string()))
                .child(div().text_size(t.font_small()).text_color(t.soft).truncate().child(about))
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.at = at;
                    let Modifiers { control, platform, .. } = event.modifiers();
                    if control || platform || !this.pick(cx) {
                        this.add(window, cx);
                    } else if this.ask {
                        this.ask_pages(window, cx);
                    } else {
                        this.insert(cx);
                    }
                }))
        });
        let on = self.search.focus_handle(cx).is_focused(window);
        let hint = tr("Citekey, title, author or year", "Clé, titre, auteur ou année");
        let empty = self.search.read(cx).text().is_empty();
        div()
            .flex()
            .flex_col()
            .gap(t.px(10.))
            .child(
                field_frame("cite-search", self.search.clone(), on, empty, hint, t).flex_none().w_full().h(t.px(36.)),
            )
            .when(!self.picked.is_empty(), |d| d.child(div().flex().flex_wrap().gap(t.px(6.)).children(picked)))
            .child(
                div()
                    .id("cite-list")
                    .max_h(t.px(320.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    }
}
