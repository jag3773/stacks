use std::{path::PathBuf, sync::Arc};

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, ElementInputHandler, EventEmitter, FocusHandle, Focusable, MouseButton,
    Pixels, Window, actions, canvas, div, ease_out_quint, prelude::*, px, svg,
};

use crate::{
    ui::line::{self, Line},
    ui::theme::Theme,
    ui::widgets::keycaps,
};
use logic::commands::Group;
use logic::lang::{fold, quoted, tr};
use logic::markdown::ListStyle;
use logic::rank::fuzzy;

const ROW: f32 = 38.;
const TITLE: f32 = 32.;

const OFFERED: usize = 10;

const LOOSE: usize = 4;

fn updates_label(on: bool) -> &'static str {
    if on {
        tr("Stop checking for updates", "Ne plus chercher les mises à jour")
    } else {
        tr("Check for updates every day", "Chercher les mises à jour chaque jour")
    }
}

fn check_label() -> &'static str {
    tr("Check for updates now", "Chercher une mise à jour maintenant")
}

fn install_label(version: &str) -> String {
    format!("{} {version}", tr("Update Stacks to", "Mettre à jour Stacks vers"))
}

fn undo_swap_label() -> &'static str {
    tr("Undo the replacement in the vault", "Annuler le remplacement dans le coffre")
}

fn list_label(style: ListStyle) -> &'static str {
    match style {
        ListStyle::Bullet => tr("Turn into a bulleted list", "Transformer en liste à puces"),
        ListStyle::Ordered => tr("Turn into a numbered list", "Transformer en liste numérotée"),
        ListStyle::Task => tr("Turn into a task list", "Transformer en liste de tâches"),
        ListStyle::Text => tr("Turn into plain text", "Transformer en texte simple"),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Setting {
    Theme,
    Font,
    Mono,
    Page,
    Wide,
    Bar,
    Motion,
}

impl Setting {
    pub fn label(self) -> &'static str {
        match self {
            Setting::Theme => tr("Theme…", "Thème…"),
            Setting::Font => tr("Font…", "Police…"),
            Setting::Mono => tr("Code font…", "Police du code…"),
            Setting::Page => tr("Page width…", "Largeur de page…"),
            Setting::Wide => tr("Wide tables…", "Grands tableaux…"),
            Setting::Bar => tr("Formatting bar…", "Barre de mise en forme…"),
            Setting::Motion => tr("Animations…", "Animations…"),
        }
    }
}

actions!(palette, [Prev, Next, Confirm, ConfirmAside, Dismiss, RemoveChoice, ChoiceUp, ChoiceDown]);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TemplateAct {
    New,
    Insert,
    Save,
}

impl TemplateAct {
    fn label(self) -> &'static str {
        match self {
            TemplateAct::New => tr("New note from a template…", "Nouvelle note depuis un modèle…"),
            TemplateAct::Insert => tr("Insert a template…", "Insérer un modèle…"),
            TemplateAct::Save => tr("Make a template of this note…", "Faire un modèle de cette note…"),
        }
    }
}

#[derive(Default)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub tags: Arc<[String]>,
    pub days: Option<u64>,
    pub said: String,
    pub faded: bool,
}

pub enum PaletteEvent {
    Open(PathBuf),
    Search(String),
    Run(&'static str),
    Create(String),
    Setting(Setting),
    Restyle(ListStyle),
    Template(TemplateAct),
    ToggleUpdates,
    CheckUpdate,
    UndoSwap,
    Remove(usize),
    Shift(usize, bool),
    InstallUpdate,
    Submit(String),
    Preview(String),
    Dismiss,
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Note(usize),
    Text(usize),
    Create,
    Updates,
    Check,
    Install,
    UndoSwap,
    Setting(Setting),
    Restyle(ListStyle),
    Template(TemplateAct),
    Command(usize),
}

struct Extra {
    item: Item,
    key: &'static str,
    label: String,
    icon: &'static str,
    group: Group,
}

pub struct Palette {
    root: PathBuf,
    pub aside: bool,
    focus: FocusHandle,
    query: Line,
    entries: Vec<Entry>,
    names: Vec<String>,
    found: Vec<(usize, String)>,
    found_for: String,
    items: Vec<Item>,
    selected: usize,
    prompt: Option<String>,
    why: Option<&'static str>,
    choices: bool,
    updates: Option<bool>,
    installable: Option<String>,
    lists: bool,
    undo_swap: bool,
    dot: Option<&'static str>,
    editable: Option<&'static str>,
    commands: Vec<logic::commands::Command>,
    here: usize,
    extras: Vec<Extra>,
    commands_only: bool,
    context: &'static str,
    top: Pixels,
    scroll: gpui::ScrollHandle,
    caret: std::rc::Rc<std::cell::Cell<Option<Pixels>>>,
    list: gpui::ScrollHandle,
    follow: std::rc::Rc<std::cell::Cell<bool>>,
    theme: Theme,
}

impl EventEmitter<PaletteEvent> for Palette {}

impl Focusable for Palette {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn starts_words(query: &str, text: &str) -> bool {
    let starts = |typed: &str| text.match_indices(typed).any(|(at, _)| !text[..at].ends_with(char::is_alphanumeric));
    query.split_whitespace().all(starts)
}

fn rank(query: &str, label: &str, also: &str) -> Option<usize> {
    let (query, label, also) = (fold(query.trim()), fold(label), fold(also));
    match () {
        _ if label.starts_with(&query) => Some(1),
        _ if starts_words(&query, &label) => Some(2),
        _ if starts_words(&query, &format!("{label} {also}")) => Some(3),
        _ if label.contains(&query) || also.contains(&query) => Some(LOOSE),
        _ => None,
    }
}

impl Palette {
    pub fn with_root(mut self, root: PathBuf) -> Self {
        self.root = root;
        self
    }

    fn folder_of(&self, path: &std::path::Path) -> String {
        path.parent()
            .and_then(|dir| dir.strip_prefix(&self.root).ok())
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn new(entries: Vec<Entry>, query: &str, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            focus: cx.focus_handle(),
            query: Line::new(query),
            names: entries.iter().map(|e| e.name.to_lowercase()).collect(),
            found: Vec::new(),
            found_for: String::new(),
            entries,
            items: Vec::new(),
            selected: 0,
            aside: false,
            root: PathBuf::new(),
            prompt: None,
            why: None,
            choices: false,
            updates: None,
            installable: None,
            lists: false,
            undo_swap: false,
            dot: None,
            editable: None,
            commands: Vec::new(),
            here: 0,
            extras: Vec::new(),
            commands_only: false,
            context: "",
            top: px(72.),
            scroll: gpui::ScrollHandle::new(),
            caret: Default::default(),
            list: gpui::ScrollHandle::new(),
            follow: Default::default(),
            theme,
        };
        this.refresh();
        this
    }

    pub fn with_updates(mut self, on: bool, installable: Option<String>) -> Self {
        self.updates = Some(on);
        self.installable = installable;
        self.refresh();
        self
    }

    pub fn with_commands(
        mut self,
        commands: Vec<logic::commands::Command>,
        here: usize,
        context: &'static str,
    ) -> Self {
        (self.commands, self.here, self.context) = (commands, here, context);
        self.refresh();
        self
    }

    pub fn with_dot(mut self, action: Option<&'static str>) -> Self {
        self.dot = action;
        self
    }

    pub fn set_dot(&mut self, action: Option<&'static str>, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.dot, action) != action {
            cx.notify();
        }
    }

    pub fn with_undo_swap(mut self, possible: bool) -> Self {
        self.undo_swap = possible;
        self.refresh();
        self
    }

    pub fn with_lists(mut self, shown: bool) -> Self {
        self.lists = shown;
        self.refresh();
        self
    }

    pub fn prompt(label: impl Into<String>, text: &str, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut this = Self { prompt: Some(label.into()), ..Self::new(Vec::new(), text, theme, cx) };
        this.refresh();
        this
    }

    pub fn saying(mut self, why: &'static str) -> Self {
        self.why = Some(why);
        self
    }

    pub fn at_top(mut self) -> Self {
        self.top = px(8.);
        self
    }

    pub fn choose(label: &str, options: Vec<String>, current: &str, theme: Theme, cx: &mut Context<Self>) -> Self {
        let entries = options.into_iter().map(|name| Entry { name, ..Entry::default() }).collect();
        let mut this = Self { prompt: Some(label.into()), choices: true, ..Self::new(entries, "", theme, cx) };
        this.refresh();
        this.go_to(this.items.iter().position(|i| this.choice(i) == Some(current)).unwrap_or(0));
        this
    }

    pub fn choose_entries(
        label: &str,
        entries: Vec<Entry>,
        current: usize,
        editable: Option<&'static str>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this =
            Self { prompt: Some(label.into()), choices: true, editable, ..Self::new(entries, "", theme, cx) };
        this.refresh();
        this.go_to(this.items.iter().position(|i| matches!(i, Item::Note(n) if *n == current)).unwrap_or(0));
        this
    }

    fn edit_choice(&mut self, edit: impl Fn(usize) -> PaletteEvent, cx: &mut Context<Self>) {
        if let Some(at) = self.chosen().filter(|at| self.editable.is_some() && at + 1 < self.entries.len()) {
            cx.emit(edit(at));
        }
    }

    pub fn select(mut self, index: usize) -> Self {
        self.go_to(index.min(self.items.len().saturating_sub(1)));
        self
    }

    #[cfg(test)]
    pub fn caret_inside(&self) -> Option<bool> {
        let (frame, caret) = (self.scroll.bounds(), self.caret.get()?);
        Some(caret >= frame.left() && caret <= frame.right())
    }

    #[cfg(test)]
    pub fn mode(&self) -> (bool, &'static str) {
        (self.commands_only, self.context)
    }

    #[cfg(test)]
    pub fn runs(&self) -> Vec<&'static str> {
        self.items
            .iter()
            .filter_map(|item| if let &Item::Command(n) = item { Some(self.commands[n].action) } else { None })
            .collect()
    }

    #[cfg(test)]
    pub fn typed_text(&self) -> &str {
        &self.query.text
    }

    #[cfg(test)]
    pub fn listed(&self) -> usize {
        self.items.len()
    }

    fn nothing_to_show(&self) -> Option<&'static str> {
        if !self.items.is_empty() || (self.prompt.is_some() && !self.choices) {
            return None;
        }
        (!self.query.text.trim().is_empty()).then(|| tr("No result", "Aucun résultat"))
    }

    pub fn chosen(&self) -> Option<usize> {
        match self.items.get(self.selected) {
            Some(Item::Note(i)) if self.choices => Some(*i),
            _ => None,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    #[cfg(test)]
    pub fn choice_at(&self, i: usize) -> Option<String> {
        self.items.get(i).and_then(|item| self.choice(item)).map(str::to_string)
    }

    #[cfg(test)]
    pub fn faded_at(&self, i: usize) -> bool {
        matches!(self.items.get(i), Some(Item::Note(n)) if self.entries[*n].faded)
    }

    fn choice(&self, item: &Item) -> Option<&str> {
        match item {
            Item::Note(i) if self.choices => Some(&self.entries[*i].name),
            _ => None,
        }
    }

    fn preview(&self, cx: &mut Context<Self>) {
        if let Some(name) = self.items.get(self.selected).and_then(|i| self.choice(i)) {
            cx.emit(PaletteEvent::Preview(name.to_string()));
        }
    }

    fn searched(&self, q: &str) -> bool {
        self.prompt.is_none() && !self.commands_only && !q.starts_with('#') && q.chars().count() >= 2
    }

    pub fn set_found(&mut self, query: &str, found: Vec<(PathBuf, String)>, cx: &mut Context<Self>) {
        if self.query.text.trim().to_lowercase() != query {
            return;
        }
        let entry = |path: PathBuf| self.entries.iter().position(|entry| entry.path == path);
        self.found = found.into_iter().filter_map(|(path, excerpt)| Some((entry(path)?, excerpt))).collect();
        self.found_for = query.to_string();
        let chosen =
            self.items.get(self.selected).copied().filter(|item| self.selected > 0 && !matches!(item, Item::Text(_)));
        self.refresh();
        self.go_to(chosen.and_then(|item| self.items.iter().position(|i| *i == item)).unwrap_or(0));
        cx.notify();
    }

    fn go_to(&mut self, at: usize) {
        self.selected = at;
        self.follow.set(true);
    }

    fn extras(&self) -> Vec<Extra> {
        let mut all = Vec::new();
        let mut add = |item, key, label: &str, icon, group| {
            all.push(Extra { item, key, label: label.to_string(), icon, group });
        };
        if self.undo_swap {
            add(Item::UndoSwap, "undo-swap", undo_swap_label(), "c-undo.svg", Group::Vault);
        }
        if let Some(version) = &self.installable {
            add(Item::Install, "install-update", &install_label(version), "sync.svg", Group::App);
        }
        if let Some(on) = self.updates {
            add(Item::Updates, "toggle-updates", updates_label(on), "sync.svg", Group::App);
            add(Item::Check, "check-update", check_label(), "sync.svg", Group::App);
        }
        if self.lists {
            for (act, key) in [(TemplateAct::Insert, "template-insert"), (TemplateAct::Save, "template-save")] {
                add(Item::Template(act), key, act.label(), "file-plus.svg", Group::Create);
            }
        }
        if self.lists && !self.commands_only {
            for (style, key, icon) in [
                (ListStyle::Bullet, "list-bullet", "list-bullet.svg"),
                (ListStyle::Ordered, "list-ordered", "list-number.svg"),
                (ListStyle::Task, "list-task", "list-task.svg"),
                (ListStyle::Text, "list-text", "c-text.svg"),
            ] {
                add(Item::Restyle(style), key, list_label(style), icon, Group::Format);
            }
        }
        for (setting, key, icon) in [
            (Setting::Font, "font", "c-text.svg"),
            (Setting::Mono, "mono", "code.svg"),
            (Setting::Page, "page", "panel.svg"),
            (Setting::Wide, "wide", "table.svg"),
            (Setting::Bar, "bar", "format.svg"),
            (Setting::Motion, "motion", "unfold.svg"),
        ] {
            add(Item::Setting(setting), key, setting.label(), icon, Group::Look);
        }
        all
    }

    fn extra(&self, item: &Item) -> Option<&Extra> {
        self.extras.iter().find(|extra| extra.item == *item)
    }

    fn doable(&self, q: &str) -> Vec<(usize, Item)> {
        let extras = self.extras.iter().filter_map(|extra| Some((rank(q, &extra.label, "")?, extra.item)));
        let twice = |label: &str| self.extras.iter().any(|extra| extra.label == label);
        let commands = self.commands.iter().enumerate().filter(|(_, c)| !twice(c.label)).filter_map(|(i, c)| {
            let keys = || (self.commands_only && rank(q, &c.keys, "").is_some()).then_some(LOOSE);
            let place = if c.named(q) { Some(0) } else { rank(q, c.label, c.also).or_else(keys) };
            Some((place?, Item::Command(i)))
        });
        let mut found: Vec<_> = extras.chain(commands).collect();
        found.sort_by_key(|&(place, _)| place);
        found
    }

    fn group(&self, item: &Item) -> Option<(Group, bool)> {
        let group = match item {
            &Item::Command(n) => self.commands[n].group,
            _ => self.extra(item)?.group,
        };
        Some((group, self.here > 0 && self.commands[0].group == group))
    }

    fn title(&self, i: usize) -> Option<&'static str> {
        if !self.query.text.trim().is_empty() {
            return None;
        }
        let (group, here) = self.group(&self.items[i]).filter(|(_, here)| self.commands_only || *here)?;
        let same = i.checked_sub(1).and_then(|before| self.group(&self.items[before])) == Some((group, here));
        (!same).then(|| group.title(here))
    }

    fn refresh(&mut self) {
        self.go_to(0);
        self.list.set_offset(Default::default());
        if self.prompt.is_some() && !self.choices {
            return self.items.clear();
        }
        if !self.commands_only && !self.choices && self.prompt.is_none() && self.query.text.starts_with('>') {
            self.query = Line::new(self.query.text[1..].trim_start());
            self.commands_only = true;
        }
        self.extras = if self.choices { Vec::new() } else { self.extras() };
        let q = self.query.text.trim().to_lowercase();
        if self.commands_only {
            self.items = if q.is_empty() {
                let mut all: Vec<Item> = (0..self.commands.len()).map(Item::Command).collect();
                all.extend(self.extras.iter().map(|extra| extra.item));
                all.sort_by_key(|item| self.group(item).map(|(group, here)| (!here, group)));
                all
            } else {
                self.doable(&q).into_iter().map(|(_, item)| item).collect()
            };
            return;
        }
        let mut items: Vec<Item> = Vec::new();
        let mut faint: Vec<Item> = Vec::new();
        if let Some(tag) = q.strip_prefix('#') {
            items.extend(
                (0..self.entries.len())
                    .filter(|&i| self.entries[i].tags.iter().any(|t| t.starts_with(tag)))
                    .map(Item::Note),
            );
        } else {
            let mut scored: Vec<(i32, usize)> =
                self.names.iter().enumerate().filter_map(|(i, name)| Some((fuzzy(&q, name)?, i))).collect();
            scored.sort_by_key(|(score, _)| -score);
            let mut named = vec![false; self.entries.len()];
            for &(score, i) in &scored {
                named[i] = true;
                let list = if score >= 0 || self.choices { &mut items } else { &mut faint };
                list.push(Item::Note(i));
            }
            if !self.choices && self.searched(&q) && q.starts_with(&self.found_for) {
                faint.extend((0..self.found.len()).filter(|&i| !named[self.found[i].0]).take(8).map(Item::Text));
            }
        }
        if self.choices {
            self.items = items;
            return;
        }
        items.truncate(8);
        faint.truncate(8 - items.len());
        if q.is_empty() {
            if self.context != "Note" {
                items.extend((0..self.here.min(self.commands.len()).min(6)).map(Item::Command));
            }
            items.extend((0..self.commands.len()).filter(|&i| self.commands[i].pinned).map(Item::Command));
            self.items = items;
            return;
        }
        let mut doable = if q.starts_with('#') { Vec::new() } else { self.doable(&q) };
        doable.truncate(OFFERED);
        let loose = doable.split_off(doable.partition_point(|&(place, _)| place < LOOSE));
        items.extend(doable.into_iter().map(|(_, item)| item));
        items.extend(faint);
        if !q.starts_with('#') && !self.names.contains(&q) {
            items.push(Item::Create);
        }
        items.extend(loose.into_iter().map(|(_, item)| item));
        self.items = items;
    }

    fn step(&mut self, by: usize, cx: &mut Context<Self>) {
        if !self.items.is_empty() {
            self.go_to((self.selected + by) % self.items.len());
            self.preview(cx);
            cx.notify();
        }
    }

    fn confirm(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.choices {
            return cx.emit(match self.items.get(index).and_then(|i| self.choice(i)) {
                Some(name) => PaletteEvent::Submit(name.to_string()),
                None => PaletteEvent::Dismiss,
            });
        }
        if self.prompt.is_some() {
            return cx.emit(PaletteEvent::Submit(self.query.text.trim().to_string()));
        }
        cx.emit(match self.items.get(index) {
            Some(Item::Note(i)) => PaletteEvent::Open(self.entries[*i].path.clone()),
            Some(Item::Text(i)) => PaletteEvent::Open(self.entries[self.found[*i].0].path.clone()),
            Some(Item::Create) => PaletteEvent::Create(self.query.text.trim().to_string()),
            Some(&Item::Restyle(style)) => PaletteEvent::Restyle(style),
            Some(&Item::Command(n)) => PaletteEvent::Run(self.commands[n].action),
            Some(&Item::Template(act)) => PaletteEvent::Template(act),
            Some(Item::Updates) => PaletteEvent::ToggleUpdates,
            Some(Item::Check) => PaletteEvent::CheckUpdate,
            Some(Item::UndoSwap) => PaletteEvent::UndoSwap,
            Some(Item::Install) => PaletteEvent::InstallUpdate,
            Some(Item::Setting(setting)) => PaletteEvent::Setting(*setting),
            None => PaletteEvent::Dismiss,
        });
    }
}

impl crate::ui::line::LineInput for Palette {
    fn line(&self) -> Option<&Line> {
        Some(&self.query)
    }

    fn line_mut(&mut self) -> Option<&mut Line> {
        Some(&mut self.query)
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        self.refresh();
        self.preview(cx);
        let q = self.query.text.trim().to_lowercase();
        if self.searched(&q) {
            cx.emit(PaletteEvent::Search(q));
        }
        cx.notify();
    }
}

crate::ui::line::line_input!(Palette);

impl Palette {
    fn height(&self, i: usize) -> Pixels {
        self.theme.px(ROW + if self.title(i).is_some() { TITLE } else { 0. })
    }

    fn command_row(
        &self,
        i: usize,
        (action, label, icon, keys): (&'static str, String, &'static str, &str),
        cx: &Context<Self>,
    ) -> gpui::Div {
        let t = self.theme;
        let on = i == self.selected;
        let title = self.title(i).map(|title| {
            div()
                .px_4()
                .h(t.px(TITLE))
                .pb(t.px(4.))
                .flex()
                .items_end()
                .text_size(t.px(11.5))
                .text_color(t.soft)
                .child(title)
        });
        let row = div()
            .id(("command", i))
            .debug_selector(move || format!("command-{action}"))
            .mx(t.px(6.))
            .px_3()
            .h(t.px(ROW))
            .rounded(t.large())
            .flex()
            .items_center()
            .gap(t.px(11.))
            .cursor_pointer()
            .when(on, |d| d.bg(t.selection))
            .when(!on, |d| d.hover(|s| s.bg(t.hover)))
            .child(svg().path(icon).size(t.px(16.)).flex_none().text_color(if on { t.accent } else { t.soft }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(self.dot == Some(action), |d| {
                d.child(
                    div()
                        .debug_selector(move || format!("command-dot-{action}"))
                        .flex_none()
                        .text_color(t.accent)
                        .child("●"),
                )
            })
            .child(keycaps(keys, t, on).debug_selector(move || format!("command-keys-{action}")).flex_none())
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| this.confirm(i, cx)));
        div().flex_none().flex().flex_col().children(title).child(row)
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, top) = (self.theme, self.top);
        let focus = self.focus.clone();
        let entity = cx.entity();
        let input = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
            },
        )
        .size_0();

        let (line, layout) = self.query.shown(t);
        let (scroll, seen, at, palette) =
            (self.scroll.clone(), self.caret.clone(), self.query.cursor(), cx.entity_id());
        let follow = canvas(
            |_, _, _| (),
            move |_, _, _, cx| {
                let Some(caret) = layout.position_for_index(at) else { return };
                let frame = scroll.bounds();
                let slide = if caret.x > frame.right() - t.px(2.) {
                    frame.right() - t.px(2.) - caret.x
                } else if caret.x < frame.left() {
                    frame.left() - caret.x
                } else {
                    t.px(0.)
                };
                seen.set(Some(caret.x));
                let mut offset = scroll.offset();
                let to = (offset.x + slide).max(-scroll.max_offset().x).min(t.px(0.));
                if (to - offset.x).abs() > t.px(0.5) {
                    offset.x = to;
                    scroll.set_offset(offset);
                    cx.defer(move |cx| cx.notify(palette));
                }
            },
        )
        .absolute()
        .size_0();

        let most = (window.viewport_size().height - top - t.px(24.)).max(t.px(180.));
        let mut end = px(0.);
        let spans: Vec<(Pixels, Pixels)> = (0..self.items.len())
            .map(|i| {
                let start = end;
                end += self.height(i);
                (start, end)
            })
            .collect();
        let from = (-self.list.offset().y).min(self.list.max_offset().y).min(end - t.px(ROW)).max(px(0.));
        let first = spans.partition_point(|&(_, below)| below <= from);
        let count = spans[first..].partition_point(|&(above, _)| above < from + most);
        let drawn = match count {
            0 => (px(0.), px(0.)),
            _ => (spans[first].0, spans[first + count - 1].1),
        };
        let chosen = spans.get(self.selected).copied();
        let (list, follow_choice) = (self.list.clone(), self.follow.clone());
        let settle = canvas(
            |_, _, _| (),
            move |_, _, _, cx| {
                let (room, mut offset) = (list.bounds().size.height, list.offset());
                let before = offset.y;
                if let (true, Some((above, below))) = (follow_choice.replace(false), chosen) {
                    if above + offset.y < px(0.) {
                        offset.y = -above;
                    } else if below + offset.y > room {
                        offset.y = room - below;
                    }
                }
                let seen = (-offset.y, (room - offset.y).min(end));
                if offset.y != before {
                    list.set_offset(offset);
                }
                if offset.y != before || seen.0 + px(0.5) < drawn.0 || seen.1 > drawn.1 + px(0.5) {
                    cx.defer(move |cx| cx.notify(palette));
                }
            },
        )
        .absolute()
        .size_0();

        let rows = self.items.iter().enumerate().skip(first).take(count).map(|(i, item)| {
            if let &Item::Command(n) = item {
                let c = &self.commands[n];
                return self.command_row(i, (c.action, c.label.to_string(), c.icon, &c.keys), cx);
            }
            if let Some(extra) = self.extra(item) {
                return self.command_row(i, (extra.key, extra.label.clone(), extra.icon, ""), cx);
            }
            let (label, detail) = match item {
                Item::Note(n) => {
                    let e = &self.entries[*n];
                    let detail = if !e.said.is_empty() {
                        e.said.clone()
                    } else if self.query.text.trim_start().starts_with('#') {
                        e.tags.iter().take(4).map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ")
                    } else {
                        self.folder_of(&e.path)
                    };
                    (e.name.clone(), detail)
                }
                Item::Text(n) => {
                    let (entry, excerpt) = &self.found[*n];
                    (self.entries[*entry].name.clone(), excerpt.clone())
                }
                _ => (
                    format!("{} {}", tr("Create", "Créer"), quoted(self.query.text.trim())),
                    tr("new note", "nouvelle note").into(),
                ),
            };
            let note = matches!(item, Item::Note(_));
            let faded = matches!(item, Item::Note(n) if self.entries[*n].faded);
            let age = match item {
                Item::Note(n) => self.entries[*n].days.map(logic::lang::age),
                _ => None,
            };
            let soft = |d: gpui::Div| d.text_size(t.font_small()).text_color(t.soft);
            div()
                .debug_selector(move || format!("palette-item-{i}"))
                .flex_none()
                .mx(t.px(6.))
                .px_3()
                .h(t.px(ROW))
                .rounded(t.large())
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .cursor_pointer()
                .when(i == self.selected, |d| d.bg(t.selection))
                .when(i != self.selected, |d| d.hover(|s| s.bg(t.hover)))
                .when(note, |d| {
                    d.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(t.px(10.))
                            .child(
                                div().min_w_0().truncate().when(faded, |d| d.text_color(t.soft)).child(label.clone()),
                            )
                            .child(
                                soft(div())
                                    .debug_selector(move || format!("palette-folder-{i}"))
                                    .truncate()
                                    .flex_none()
                                    .max_w(gpui::relative(0.4))
                                    .child(detail.clone()),
                            ),
                    )
                })
                .when(!note, |d| {
                    d.child(
                        div()
                            .truncate()
                            .when(matches!(item, Item::Text(_)), |d| d.flex_none().max_w(t.px(220.)))
                            .child(label),
                    )
                    .child(
                        div()
                            .truncate()
                            .when(!matches!(item, Item::Text(_)), |d| d.flex_none())
                            .text_color(if i == self.selected { t.text } else { t.soft })
                            .text_size(t.font_small())
                            .child(detail),
                    )
                })
                .children(age.map(|age| {
                    soft(div())
                        .debug_selector(move || format!("palette-age-{i}"))
                        .flex_none()
                        .min_w(t.px(56.))
                        .whitespace_nowrap()
                        .text_right()
                        .child(age)
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| this.confirm(i, cx)))
        });

        let footer = ((self.prompt.is_none() || self.editable.is_some()) && !self.items.is_empty()).then(|| {
            let hint = |keys: String, what: &'static str| {
                div().flex().items_center().gap(t.px(6.)).child(keycaps(&keys, t, false)).child(what)
            };
            let hints = if let Some(removes) = self.editable {
                vec![
                    hint(crate::ui::keys::of(cx, &Confirm), tr("switch", "changer")),
                    hint(crate::ui::keys::of(cx, &RemoveChoice), removes),
                    hint(crate::ui::keys::of(cx, &ChoiceUp), tr("move up", "monter")),
                    hint(crate::ui::keys::of(cx, &ChoiceDown), tr("move down", "descendre")),
                ]
            } else if self.commands_only {
                vec![hint(crate::ui::keys::of(cx, &Confirm), tr("run", "lancer"))]
            } else {
                vec![
                    hint(crate::ui::keys::of(cx, &Confirm), tr("open", "ouvrir")),
                    hint(crate::ui::keys::of(cx, &ConfirmAside), tr("in the other pane", "dans l'autre volet")),
                    hint(">".into(), tr("commands", "commandes")),
                ]
            };
            div()
                .debug_selector(|| "palette-footer".into())
                .flex_none()
                .mt(t.px(6.))
                .px(t.px(18.))
                .py(t.px(10.))
                .border_t_1()
                .border_color(t.code_bg)
                .flex()
                .flex_wrap()
                .gap_x(t.px(16.))
                .gap_y(t.px(4.))
                .text_size(t.font_small())
                .text_color(t.soft)
                .children(hints)
        });

        let root = div()
            .absolute()
            .inset_0()
            .occlude()
            .key_context(crate::ui::keys::context::PALETTE_LINE)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Prev, _, cx| this.step(this.items.len().max(1) - 1, cx)))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(this.selected, cx)))
            .on_action(cx.listener(|this, _: &ConfirmAside, _, cx| {
                this.aside = true;
                this.confirm(this.selected, cx)
            }))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(PaletteEvent::Dismiss)))
            .on_action(cx.listener(|this, _: &RemoveChoice, _, cx| this.edit_choice(PaletteEvent::Remove, cx)))
            .on_action(
                cx.listener(|this, _: &ChoiceUp, _, cx| this.edit_choice(|at| PaletteEvent::Shift(at, true), cx)),
            )
            .on_action(
                cx.listener(|this, _: &ChoiceDown, _, cx| this.edit_choice(|at| PaletteEvent::Shift(at, false), cx)),
            )
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Dismiss)));
        line::keys(
            root,
            cx,
            |this| Some(&mut this.query),
            |this, cx| {
                this.refresh();
                this.preview(cx);
            },
        )
        .flex()
        .justify_center()
        .items_start()
        .child(
            crate::ui::widgets::floating(t)
                .debug_selector(|| "palette-panel".into())
                .mt(self.top)
                .w(t.px(560.))
                .max_w_full()
                .max_h(most)
                .flex()
                .flex_col()
                .pb(t.px(if footer.is_some() { 0. } else { 6. }))
                .text_size(t.px(14.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex_none()
                        .h(t.px(52.))
                        .px(t.px(18.))
                        .mb(t.px(6.))
                        .border_b_1()
                        .border_color(t.code_bg)
                        .flex()
                        .items_center()
                        .text_size(t.px(15.))
                        .overflow_hidden()
                        .child(input)
                        .when(self.commands_only, |d| {
                            d.child(
                                svg().path("search.svg").size(t.px(16.)).flex_none().mr(t.px(10.)).text_color(t.soft),
                            )
                        })
                        .child(
                            div()
                                .id("palette-line")
                                .min_w_0()
                                .overflow_x_scroll()
                                .track_scroll(&self.scroll)
                                .flex()
                                .child(line.flex_none().pr(t.px(2.)).whitespace_nowrap())
                                .child(follow),
                        )
                        .when(self.query.text.is_empty(), |d| {
                            d.child(div().min_w_0().truncate().text_color(t.soft).child(
                                self.prompt.clone().unwrap_or_else(|| {
                                    match self.commands_only {
                                        true => tr("Search a command…", "Rechercher une commande…").into(),
                                        false => tr(
                                            "Find or create a note, run a command, #tag…",
                                            "Chercher ou créer une note, lancer une commande, #tag…",
                                        )
                                        .into(),
                                    }
                                }),
                            ))
                        })
                        .when(!self.query.text.is_empty(), |d| {
                            d.children(self.prompt.clone().map(|label| {
                                div()
                                    .ml_auto()
                                    .pl_3()
                                    .flex_none()
                                    .max_w(gpui::relative(0.45))
                                    .truncate()
                                    .text_size(t.font_small())
                                    .text_color(t.soft)
                                    .child(label)
                            }))
                        })
                        .when(self.commands_only && !self.context.is_empty(), |d| {
                            d.child(div().flex_1()).child(
                                div()
                                    .debug_selector(|| "palette-context".into())
                                    .flex_none()
                                    .px(t.px(7.))
                                    .py(t.px(1.))
                                    .rounded(t.small())
                                    .bg(t.code_bg)
                                    .text_size(t.px(11.5))
                                    .text_color(t.soft)
                                    .child(self.context),
                            )
                        }),
                )
                .children(self.why.map(|why| {
                    div()
                        .debug_selector(|| "palette-why".into())
                        .flex_none()
                        .px(t.px(18.))
                        .py(t.px(6.))
                        .text_size(t.font_body())
                        .text_color(t.soft)
                        .child(why)
                }))
                .when(!self.items.is_empty(), |d| {
                    d.child(
                        div()
                            .id("palette-list")
                            .debug_selector(|| "palette-list".into())
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.list)
                            .flex()
                            .flex_col()
                            .child(div().flex_none().h(drawn.0))
                            .children(rows)
                            .child(div().flex_none().h(end - drawn.1)),
                    )
                    .child(settle)
                })
                .children(footer)
                .children(self.nothing_to_show().map(|said| {
                    div()
                        .debug_selector(|| "palette-empty".into())
                        .px_4()
                        .py_3()
                        .text_center()
                        .text_size(t.font_body())
                        .text_color(t.soft)
                        .child(said)
                }))
                .with_animation(
                    "palette-in",
                    Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                    move |panel, delta| panel.opacity(delta).mt(top - t.px(8.) * (1. - delta)),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{LOOSE, rank};

    #[test]
    fn finds_commands_by_words() {
        let command = |query: &str, label: &str| rank(query, label, "").is_some();
        assert!(command("folder", "New folder"));
        assert!(command("new fol", "New folder"));
        assert!(command("theme", "Thème…"));
        assert!(command("coeur", "Cœur"));
        assert!(command("l'aide", "Ouvrir l’aide"));
        assert!(command("l’aide", "Ouvrir l'aide"));
        assert!(command("", "Change vault…"));
        assert!(!command("plan", "Annuler le remplacement dans le coffre"));
        assert!(!command("nvf", "New folder"));
    }

    #[test]
    fn the_words_typed_are_looked_for_in_the_label_and_the_other_names_together() {
        let add = |query| rank(query, "Add source", "reference doi isbn");
        assert_eq!((add("add reference"), add("reference add"), add("ad ref")), (Some(3), Some(3), Some(3)));
        assert_eq!((add("add"), add("sou"), add("doi")), (Some(1), Some(2), Some(3)));
        assert_eq!((add("add note"), add("addreference")), (None, None), "every word is needed");
        assert_eq!(rank("graph", "Export bibliography", ""), Some(LOOSE));
    }
}
