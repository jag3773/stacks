//! A value drawn as its kind shows best, and cut at its links.

use super::*;
use gpui::{Div, Stateful, div, svg};
use logic::{
    front::is_date,
    markdown::{self, WikiLink},
};

/// A value cut into what is plain text and what is a link, each with the words to show.
pub(super) fn pieces(text: &str) -> Vec<(String, Option<Link>)> {
    let (mut out, mut done) = (Vec::new(), 0);
    for (at, link) in markdown::links(text) {
        let shown = match &link {
            // `#fff` in a value is a colour more often than a tag.
            Link::Tag(_) => continue,
            Link::Wiki(_) => {
                let link = WikiLink::parse(&text[at.start + 2..at.end - 2]);
                link.alias.unwrap_or(link.to).trim().to_string()
            }
            Link::Url(address) | Link::File(address) => {
                let named = text[at.clone()].strip_prefix('[').and_then(|rest| rest.split_once(']'));
                named.map_or(address.clone(), |(name, _)| name.to_string())
            }
        };
        if at.start > done {
            out.push((text[done..at.start].to_string(), None));
        }
        out.push((shown, Some(link)));
        done = at.end;
    }
    if done < text.len() || out.is_empty() {
        out.push((text[done..].to_string(), None));
    }
    out
}

impl PropertyCard {
    /// The value as its kind shows best: a box to check, one chip per item, a day, text with its links.
    pub(super) fn render_value(
        &self,
        cell: Stateful<Div>,
        i: usize,
        Property { name, value, one_line }: &Property,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        match value {
            PropertyValue::Bool(on) => cell.cursor_pointer().child(self.render_box(*on)).child(
                div().ml(t.px(8.)).text_color(t.soft).child(if *on { tr("Yes", "Oui") } else { tr("No", "Non") }),
            ),
            value if !one_line => cell
                .cursor_pointer()
                .child(div().min_w_0().truncate().text_color(t.soft).child(value.text().replace('\n', " "))),
            PropertyValue::List(items) => {
                cell.cursor_text().child(div().py(t.px(3.)).min_w_0().flex().flex_wrap().gap(t.px(4.)).children(
                    items.iter().enumerate().map(|(n, item)| {
                        div()
                            .debug_selector(move || format!("property-chip-{i}-{n}"))
                            .max_w_full()
                            .px(t.px(6.))
                            .rounded(t.small())
                            .bg(t.code_bg)
                            .child(self.render_text(("property-item", i * 1000 + n), name, item, cx))
                    }),
                ))
            }
            other => {
                let text = other.text();
                cell.cursor_text()
                    .when(is_date(&text), |d| {
                        d.child(
                            svg().path("c-calendar.svg").size(t.px(14.)).mr(t.px(6.)).flex_none().text_color(t.soft),
                        )
                    })
                    .child(self.render_text(("property-text", i), name, &text, cx))
            }
        }
    }

    fn render_box(&self, on: bool) -> Div {
        let t = self.theme;
        div()
            .size(t.px(15.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(t.small())
            .border_1()
            .border_color(if on { t.accent } else { t.line })
            .when(on, |d| d.bg(t.accent).child(svg().path("check.svg").size(t.px(13.)).flex_none().text_color(t.bg)))
    }

    /// Text on one line, its links underlined and ready to click.
    fn render_text(&self, id: (&'static str, usize), name: &str, text: &str, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let found = match name {
            "tags" | "tag" if !text.is_empty() => {
                let tag = text.trim_start_matches('#').to_string();
                vec![(tag.clone(), Some(Link::Tag(tag.to_lowercase())))]
            }
            _ => pieces(text),
        };
        div().min_w_0().flex().whitespace_nowrap().overflow_hidden().children(found.into_iter().enumerate().map(
            |(n, (shown, link))| {
                let Some(link) = link else { return div().min_w_0().truncate().child(shown).into_any_element() };
                div()
                    .id(gpui::ElementId::NamedInteger(id.0.into(), (id.1 * 100 + n) as u64))
                    .debug_selector(move || format!("{}-link-{}-{n}", id.0, id.1))
                    .min_w_0()
                    .truncate()
                    .text_color(t.accent)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(cx.listener(move |_, e: &gpui::ClickEvent, _, cx| {
                        // The link opens; its cell is not typed in.
                        cx.stop_propagation();
                        cx.emit(CardEvent::Open(link.clone(), e.modifiers().shift));
                    }))
                    .child(shown)
                    .into_any_element()
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_cut_at_its_links() {
        let shown =
            |text: &str| pieces(text).into_iter().map(|(shown, link)| (shown, link.is_some())).collect::<Vec<_>>();
        let one = |text: &str, link| vec![(text.to_string(), link)];
        assert_eq!(shown("reading"), one("reading", false));
        assert_eq!(shown(""), one("", false));
        assert_eq!(shown("#fff"), one("#fff", false));
        assert_eq!(shown("[[Andy Clark]]"), one("Andy Clark", true));
        assert_eq!(shown("[[a/Clark#Life|Andy]]"), one("Andy", true));
        assert_eq!(shown("[site](https://a.org)"), one("site", true));
        assert_eq!(shown("[the paper](a%20b/c.md)"), one("the paper", true));
        assert_eq!(
            shown("voir [[É]] et https://a.org/x ici"),
            [("voir ", false), ("É", true), (" et ", false), ("https://a.org/x", true), (" ici", false)]
                .map(|(text, link)| (text.to_string(), link))
        );
    }
}
