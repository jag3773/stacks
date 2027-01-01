use super::*;
use crate::views::field::{Field, FieldEvent};

type Asked = (u64, String, logic::search::FindOptions, Option<Range<usize>>);

pub(super) struct Finder {
    pub(super) query: Entity<Field>,
    pub(super) with: Entity<Field>,
    pub(super) replace: bool,
    pub(super) options: logic::search::FindOptions,
    pub(super) span: Option<Range<usize>>,
    pub(super) inside: bool,
    pub(super) hits: Vec<Range<usize>>,
    pub(super) at: usize,
    key: Option<Asked>,
    _fields: [gpui::Subscription; 2],
}

impl Finder {
    pub(super) fn query(&self, cx: &App) -> String {
        self.query.read(cx).text().to_string()
    }

    fn aim(&self, ready: bool, cx: &App) -> FocusHandle {
        let to = if self.replace && ready && !self.query.read(cx).text().is_empty() { &self.with } else { &self.query };
        to.focus_handle(cx)
    }

    fn scope(&self, len: usize) -> Option<Range<usize>> {
        self.span.clone().filter(|_| self.inside).map(|span| span.start.min(len)..span.end.min(len))
    }
}

impl Editor {
    #[cfg(test)]
    pub fn finding(&self, cx: &App) -> Option<(String, usize, usize)> {
        let find = self.find.as_ref()?;
        Some((find.query(cx), if find.hits.is_empty() { 0 } else { find.at + 1 }, find.hits.len()))
    }

    #[cfg(test)]
    pub fn find_mode(&self, window: &Window, cx: &App) -> Option<(bool, bool)> {
        let find = self.find.as_ref()?;
        Some((find.replace, find.with.focus_handle(cx).is_focused(window)))
    }

    #[cfg(test)]
    pub fn find_fields(&self) -> Option<(Entity<Field>, Entity<Field>)> {
        self.find.as_ref().map(|find| (find.query.clone(), find.with.clone()))
    }

    pub fn search(&self, cx: &App) -> Option<logic::search::Swap> {
        let find = self.find.as_ref().or(self.found.as_ref())?;
        let with = find.with.read(cx).text().to_string();
        Some(logic::search::Swap { query: find.query(cx), with, options: find.options })
    }

    pub fn show_match(&mut self, swap: &logic::search::Swap, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut find = match self.find.take().or_else(|| self.found.take()) {
            Some(find) => find,
            None => self.new_finder(window, cx),
        };
        find.query.update(cx, |field, cx| field.set(&swap.query, cx));
        find.with.update(cx, |field, cx| field.set(&swap.with, cx));
        (find.options, find.span, find.inside, find.key) = (swap.options, None, false, None);
        self.find = Some(find);
        self.sel = at.min(self.content.len())..at.min(self.content.len());
        self.find_changed(cx);
        window.focus(&self.focus, cx);
    }

    fn new_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Finder {
        let theme = self.theme;
        let (query, with) =
            (cx.new(|cx| Field::new("", theme, cx).scrolling()), cx.new(|cx| Field::new("", theme, cx).scrolling()));
        let on = |replacing: bool| {
            move |this: &mut Self,
                  _: &Entity<Field>,
                  event: &FieldEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| match event {
                FieldEvent::Changed if replacing => cx.notify(),
                FieldEvent::Changed => this.find_changed(cx),
                FieldEvent::Done if replacing => this.replace_one(cx),
                FieldEvent::Done => this.find_step(true, window, cx),
                FieldEvent::Cancel => this.close_find(window, cx),
            }
        };
        let fields = [cx.subscribe_in(&query, window, on(false)), cx.subscribe_in(&with, window, on(true))];
        Finder {
            query,
            with,
            replace: false,
            options: logic::search::FindOptions::default(),
            span: None,
            inside: false,
            hits: Vec::new(),
            at: 0,
            key: None,
            _fields: fields,
        }
    }

    pub(super) fn open_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (was_open, picked_any) = (self.find.is_some(), !self.sel.is_empty());
        let mut find = match self.find.take().or_else(|| self.found.take()) {
            Some(find) => find,
            None => self.new_finder(window, cx),
        };
        let shown = find.hits.get(find.at) == Some(&self.sel)
            && logic::search::replacements(&self.content, &find.query(cx), "", find.options)
                .iter()
                .any(|(hit, _)| *hit == self.sel);
        let picked = (picked_any && !shown).then(|| (self.sel.clone(), self.content[self.sel.clone()].to_string()));
        match picked {
            Some((_, text)) if !text.contains('\n') => find.query.update(cx, |field, cx| field.set(&text, cx)),
            Some((range, _)) => (find.span, find.inside) = (Some(range), true),
            None if !was_open => find.query.update(cx, |field, cx| field.select_all(cx)),
            None => {}
        }
        if !was_open {
            find.with.update(cx, |field, cx| field.select_all(cx));
        }
        find.replace = replace;
        window.focus(&find.aim(was_open || picked_any, cx), cx);
        self.find = Some(find);
        self.find_changed(cx);
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.found = self.find.take();
        if self.vim_commands() {
            self.sel.end = self.sel.start;
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn flip_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.replace = !find.replace;
            window.focus(&find.aim(true, cx), cx);
        }
        cx.notify();
    }

    pub(super) fn find_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = self.find.as_ref().filter(|find| find.replace) {
            let to = if find.with.focus_handle(cx).is_focused(window) { &find.query } else { &find.with };
            window.focus(&to.focus_handle(cx), cx);
        }
        cx.notify();
    }

    pub(super) fn refresh_find(&mut self, cx: &App) -> bool {
        let (version, from, len) = (self.version, self.sel.start, self.content.len());
        let Some(find) = &mut self.find else {
            return false;
        };
        let (query, scope) = (find.query(cx), find.scope(len));
        let key = (version, query.clone(), find.options, scope.clone());
        if find.key.as_ref() == Some(&key) {
            return false;
        }
        let inside =
            |hit: &Range<usize>| scope.as_ref().is_none_or(|scope| scope.start <= hit.start && hit.end <= scope.end);
        find.hits = logic::search::replacements(&self.content, &query, "", find.options)
            .into_iter()
            .map(|(hit, _)| hit)
            .filter(inside)
            .collect();
        find.at = find.hits.iter().position(|hit| hit.start >= from).unwrap_or(0);
        find.key = Some(key);
        true
    }

    pub(super) fn show_hit(&mut self, cx: &mut Context<Self>) {
        if let Some(hit) = self.find.as_ref().and_then(|find| find.hits.get(find.at).cloned()) {
            self.sel = hit;
            self.reversed = false;
            self.typing = false;
            self.more.clear();
            self.goal_x = None;
            self.grid = None;
            self.reveal = true;
        }
        cx.notify();
    }

    pub(super) fn find_step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_none() {
            return self.open_find(false, window, cx);
        }
        self.refresh_find(cx);
        if let Some(find) = &mut self.find
            && let n @ 1.. = find.hits.len()
        {
            find.at = if forward { (find.at + 1) % n } else { (find.at + n - 1) % n };
        }
        self.show_hit(cx);
    }

    pub(super) fn replacements(&self, cx: &App) -> Option<Vec<(Range<usize>, String)>> {
        let find = self.find.as_ref().filter(|find| find.replace)?;
        let with = find.with.read(cx).text().to_string();
        let scope = find.scope(self.content.len());
        let inside = |(hit, _): &(Range<usize>, String)| {
            scope.as_ref().is_none_or(|scope| scope.start <= hit.start && hit.end <= scope.end)
        };
        Some(
            logic::search::replacements(&self.content, &find.query(cx), &with, find.options)
                .into_iter()
                .filter(inside)
                .collect(),
        )
    }

    fn shift_span(&mut self, hit: &Range<usize>, put: usize) {
        if let Some(span) = self
            .find
            .as_mut()
            .and_then(|find| find.span.as_mut())
            .filter(|span| span.start <= hit.start && hit.end <= span.end)
        {
            span.end = span.end + put - hit.len();
        }
    }

    pub(super) fn replace_one(&mut self, cx: &mut Context<Self>) {
        self.refresh_find(cx);
        let hit = self.find.as_ref().and_then(|find| find.hits.get(find.at).cloned());
        let Some((hit, with)) = hit.and_then(|hit| self.replacements(cx)?.into_iter().find(|(range, _)| *range == hit))
        else {
            return cx.notify();
        };
        self.edit(hit.clone(), &with, cx);
        self.realign(cx);
        self.shift_span(&hit, with.len());
        self.refresh_find(cx);
        self.show_hit(cx);
    }

    pub(super) fn replace_in_vault(&mut self, cx: &mut Context<Self>) {
        let Some(find) = self.find.as_ref().filter(|find| find.replace) else { return };
        let (query, with) = (find.query(cx), find.with.read(cx).text().to_string());
        if !query.is_empty() {
            cx.emit(EditorEvent::Swap(logic::search::Swap { query, with, options: find.options }));
        }
    }

    pub(super) fn replace_all(&mut self, cx: &mut Context<Self>) {
        self.refresh_find(cx);
        let Some(hits) = self.replacements(cx) else {
            return;
        };
        let Some(first) = hits.first().map(|(hit, _)| hit.start) else {
            return;
        };
        let mut text = String::with_capacity(self.content.len());
        let mut done = 0;
        for (hit, with) in &hits {
            text.push_str(&self.content[done..hit.start]);
            text.push_str(with);
            done = hit.end;
        }
        text.push_str(&self.content[done..]);
        let grown = text.len() as isize - self.content.len() as isize;
        self.last_edit = None;
        self.splice(0..self.content.len(), &text, cx);
        if let Some(span) = self.find.as_mut().and_then(|find| find.span.as_mut()) {
            span.end = span.end.saturating_add_signed(grown);
        }
        self.sel = first..first;
        self.reversed = false;
        self.refresh_find(cx);
        cx.notify();
    }

    pub(super) fn find_changed(&mut self, cx: &mut Context<Self>) {
        if self.refresh_find(cx) { self.show_hit(cx) } else { cx.notify() }
    }

    pub(super) fn find_flip(&mut self, option: logic::search::FindOption, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            if cfg!(target_os = "macos") {
                cx.propagate();
            }
            return;
        };
        find.options.flip(option);
        self.find_changed(cx);
    }

    pub(super) fn find_flip_inside(&mut self, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.inside ^= true;
        }
        self.find_changed(cx);
    }

    pub(super) fn find_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let (t, find) = (self.theme, self.find.as_ref()?);
        let keys = |action: &dyn gpui::Action| crate::ui::keys::of(cx, action);
        let field = |id: &'static str, field: &Entity<Field>, hint: &'static str| {
            let (on, empty) = (field.focus_handle(cx).is_focused(window), field.read(cx).text().is_empty());
            crate::ui::widgets::field_frame(id, field.clone(), on, empty, hint, t)
        };
        let toggle = |id, label, on, name, keys| crate::ui::widgets::toggle(id, label, on, name, keys, t);
        let icon = |id: &'static str, icon: &'static str, on: bool, tip: &'static str, keys: String| {
            crate::ui::widgets::button(id, icon, on, t)
                .debug_selector(move || id.to_string())
                .tooltip(crate::ui::widgets::tip(tip, keys, t))
        };
        let query = find.query(cx);
        let count = match (query.is_empty(), find.hits.len()) {
            (true, _) => String::new(),
            (false, _) if logic::search::broken(&query, find.options) => {
                tr("Invalid expression", "Expression invalide").into()
            }
            (false, 0) => tr("No results", "Aucun résultat").into(),
            (false, n) => format!("{} / {n}", find.at + 1),
        };
        let flip = |option| cx.listener(move |this, _: &gpui::ClickEvent, _, cx| this.find_flip(option, cx));
        let chevron = crate::ui::widgets::button(
            "find-chevron",
            if find.replace { "chevron-down.svg" } else { "chevron-right.svg" },
            false,
            t,
        )
        .debug_selector(|| "find-chevron".into())
        .tooltip(crate::ui::widgets::tip(tr("Replace", "Remplacer"), keys(&FindReplace), t))
        .on_click(cx.listener(|this, _, window, cx| this.flip_replace(window, cx)));
        let first = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(chevron)
            .child(field("find-query", &find.query, tr("Find", "Chercher")))
            .child(
                div()
                    .debug_selector(|| "find-count".into())
                    .flex_none()
                    .text_size(t.font_small())
                    .text_color(t.soft)
                    .child(count),
            )
            .children(crate::ui::widgets::find_toggles(
                ["find-case", "find-word", "find-regex"],
                find.options,
                [keys(&FindCase), keys(&FindWord), keys(&FindRegex)],
                t,
                flip,
            ))
            .children(find.span.as_ref().map(|_| {
                icon(
                    "find-inside",
                    "in-selection.svg",
                    find.inside,
                    tr("In the selected lines only", "Seulement dans les lignes choisies"),
                    String::new(),
                )
                .on_click(cx.listener(|this, _, _, cx| this.find_flip_inside(cx)))
            }));
        let second = find.replace.then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(div().flex_none().w(t.px(28.)))
                .child(field("find-with", &find.with, tr("Replace with", "Remplacer par")))
                .child(
                    icon(
                        "replace-one",
                        "replace-one.svg",
                        false,
                        tr("Replace this match", "Remplacer ce passage"),
                        keys(&FindEnter),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.replace_one(cx))),
                )
                .child(
                    icon(
                        "replace-all",
                        "replace-all.svg",
                        false,
                        tr("Replace all", "Tout remplacer"),
                        keys(&ReplaceAll),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.replace_all(cx))),
                )
                .child(
                    toggle(
                        "replace-vault",
                        tr("Vault…", "Coffre…"),
                        false,
                        tr(
                            "Replace in the whole vault, after showing the count",
                            "Remplacer dans tout le coffre, après en avoir montré le compte",
                        ),
                        keys(&ReplaceInVault),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.replace_in_vault(cx))),
                )
        });
        let bar = div()
            .id("find-bar")
            .debug_selector(|| "find-bar".into())
            .key_context(crate::ui::keys::context::FIND)
            .w(t.px(400.))
            .max_w_full()
            .p_1p5()
            .rounded(t.large())
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .text_size(t.font_body())
            .text_color(t.text)
            .cursor(CursorStyle::Arrow)
            .flex()
            .flex_col()
            .gap_1p5()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(false, window, cx)))
            .on_action(cx.listener(|this, _: &FindReplace, window, cx| this.open_find(true, window, cx)))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| this.find_step(true, window, cx)))
            .on_action(cx.listener(|this, _: &FindPrev, window, cx| this.find_step(false, window, cx)))
            .on_action(
                cx.listener(|this, _: &crate::views::palette::Prev, window, cx| this.find_step(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &crate::views::palette::Next, window, cx| this.find_step(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &FindSwitch, window, cx| this.find_switch(window, cx)))
            .on_action(cx.listener(|this, _: &FindEnter, window, cx| {
                match this.find.as_ref().is_some_and(|find| find.with.focus_handle(cx).is_focused(window)) {
                    true => this.replace_one(cx),
                    false => this.find_step(true, window, cx),
                }
            }))
            .on_action(cx.listener(|this, _: &FindCase, _, cx| this.find_flip(logic::search::FindOption::Case, cx)))
            .on_action(cx.listener(|this, _: &FindWord, _, cx| this.find_flip(logic::search::FindOption::Word, cx)))
            .on_action(cx.listener(|this, _: &FindRegex, _, cx| this.find_flip(logic::search::FindOption::Regex, cx)))
            .on_action(cx.listener(|this, _: &ReplaceAll, _, cx| this.replace_all(cx)))
            .on_action(cx.listener(|this, _: &ReplaceInVault, _, cx| this.replace_in_vault(cx)))
            .child(first)
            .children(second);
        Some(div().id("find-place").absolute().top(t.px(52.)).left_4().right_4().flex().justify_end().child(bar))
    }
}
