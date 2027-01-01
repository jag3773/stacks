//! The vault search of the side panel (Ctrl+Shift+F): the matches of a search, note by note, found in the
//! background by reading the files; the replacing is in `replacing.rs`. The documents under them: `documents.rs`.

use std::{
    collections::HashSet,
    hash::{Hash, Hasher},
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

use super::*;
use editor::{Find, FindCase, FindRegex, FindReplace, FindSwitch, FindWord, ReplaceAll, ReplaceInVault};
use field::{Field, FieldEvent};
use gpui::{HighlightStyle, ScrollStrategy, StyledText, Task, TextRun, UniformListScrollHandle, uniform_list};
use logic::search::{Hit, Swap};

/// Matches kept at most: past that, nobody reads the list, and a search of one letter must not fill the memory.
// ponytail: the count shown stops there too; the replacement counts by itself, without a limit.
const MOST: usize = 20_000;
/// The size of the text of a match, and what its row holds besides the text and the line number, at scale 1.
const HIT_TEXT: f32 = 12.5;
const AROUND_HIT: f32 = 80.;

/// A note where the search was found, with its matches, or a document.
pub(super) struct Group {
    path: PathBuf,
    name: String,
    /// The lines that hold a match, and no other: the matches are places in it.
    lines: String,
    hits: Vec<Hit>,
    /// Where each match starts in the note itself. In a document, its rank.
    starts: Vec<usize>,
    /// A PDF, a book: the lines are its passages, their number is a page, and nothing is replaced in it.
    document: bool,
}

impl Group {
    fn new(path: PathBuf, name: String, text: &str, found: Vec<Hit>) -> Group {
        let mut group =
            Group { path, name, lines: String::new(), hits: Vec::new(), starts: Vec::new(), document: false };
        // Where the last line kept was in the note, and where it is now.
        let mut last: Option<(Range<usize>, usize)> = None;
        for hit in found {
            let at = match &last {
                Some((span, at)) if *span == hit.span => *at,
                _ => {
                    let at = group.lines.len();
                    group.lines.push_str(&text[hit.span.clone()]);
                    last = Some((hit.span.clone(), at));
                    at
                }
            };
            let moved = |place: usize| place.min(hit.span.end) - hit.span.start + at;
            group.starts.push(hit.at.start);
            group.hits.push(Hit {
                line: hit.line,
                span: moved(hit.span.start)..moved(hit.span.end),
                at: moved(hit.at.start)..moved(hit.at.end),
            });
        }
        group
    }

    pub(super) fn of_document(path: PathBuf, name: String, lines: String, hits: Vec<Hit>) -> Group {
        Group { path, name, lines, starts: (0..hits.len()).collect(), hits, document: true }
    }

    /// What a row says of where a match is: its line, or its page if there is one.
    fn place(&self, hit: &Hit) -> String {
        match (self.document, hit.line) {
            (false, line) => line.to_string(),
            (true, 0) => String::new(),
            (true, page) => format!("p. {page}"),
        }
    }
}

/// Reads the notes and finds `swap` in them, by name, until `stop`.
// ponytail: every file is read again for each search: the index knows words by their beginning, not a piece of
// a word nor an expression. Narrow the notes to read with it if a much bigger vault makes the wait felt.
fn find_in(mut notes: Vec<(PathBuf, String)>, swap: &Swap, stop: &AtomicBool) -> Vec<Group> {
    notes.sort_by_cached_key(|(path, name)| (name.to_lowercase(), path.clone()));
    let (mut groups, mut found) = (Vec::new(), 0);
    for (path, name) in notes {
        if stop.load(Ordering::Relaxed) || found >= MOST {
            break;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let mut hits = logic::search::hits(&text, swap);
        hits.truncate(MOST - found);
        found += hits.len();
        if !hits.is_empty() {
            groups.push(Group::new(path, name, &text, hits));
        }
    }
    groups
}

/// A row of the results: a note's header, or one of its matches.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Note(usize),
    Hit(usize, usize),
}

pub(super) struct VaultFind {
    query: Entity<Field>,
    with: Entity<Field>,
    /// The replace line shows.
    replace: bool,
    options: logic::search::FindOptions,
    /// The notes, then the documents.
    groups: Vec<Group>,
    /// Notes whose matches are hidden under their header.
    folded: HashSet<PathBuf>,
    /// Matches set aside (note, byte where they start): not listed, not replaced.
    // ponytail: known by their byte, an edit above one in its note moves it; keyed by the line's text if it misleads.
    dismissed: HashSet<(PathBuf, usize)>,
    /// Selected row, moved by the arrows of the search field.
    sel: usize,
    scroll: UniformListScrollHandle,
    /// The search running in the background; dropped, it stops.
    busy: Option<Task<()>>,
    stop: Arc<AtomicBool>,
    /// The search, and the notes (`seen`), the results were computed for.
    asked: Option<Swap>,
    seen: u64,
    pub(super) documents: documents::DocumentFind,
    _fields: [gpui::Subscription; 2],
}

impl VaultFind {
    fn swap(&self, cx: &App) -> Swap {
        let (query, with) = (self.query.read(cx).text().to_string(), self.with.read(cx).text().to_string());
        Swap { query, with, options: self.options }
    }

    fn kept<'a>(&'a self, group: &'a Group) -> impl Iterator<Item = (usize, &'a Hit)> {
        let shown = |h: usize| !self.dismissed.contains(&(group.path.clone(), group.starts[h]));
        group.hits.iter().enumerate().filter(move |(h, _)| shown(*h))
    }

    /// The rows as listed: each note that still has a match, then its matches unless folded.
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (g, group) in self.groups.iter().enumerate() {
            let kept: Vec<usize> = self.kept(group).map(|(h, _)| h).collect();
            if kept.is_empty() {
                continue;
            }
            rows.push(Row::Note(g));
            if !self.folded.contains(&group.path) {
                rows.extend(kept.into_iter().map(|h| Row::Hit(g, h)));
            }
        }
        rows
    }

    /// Matches, notes and documents listed.
    fn counts(&self) -> (usize, usize, usize) {
        let each = self.groups.iter().map(|group| (group.document, self.kept(group).count())).filter(|(_, n)| *n > 0);
        each.fold((0, 0, 0), |(hits, notes, documents), (document, n)| {
            (hits + n, notes + usize::from(!document), documents + usize::from(document))
        })
    }

    /// The vault they are in is left.
    pub(super) fn forget_documents(&mut self) {
        self.documents = Default::default();
        self.list_documents(Vec::new());
    }

    /// What a row shows: the lists change under the selection.
    fn shown(&self, row: &Row) -> (PathBuf, Option<usize>) {
        match *row {
            Row::Note(g) => (self.groups[g].path.clone(), None),
            Row::Hit(g, hit) => (self.groups[g].path.clone(), Some(self.groups[g].starts[hit])),
        }
    }

    /// The row the arrows chose. The first is where they start from: it is the first of any list.
    fn chosen(&self) -> Option<(PathBuf, Option<usize>)> {
        self.rows().get(self.sel).filter(|_| self.sel > 0).map(|row| self.shown(row))
    }

    fn choose(&mut self, chosen: Option<(PathBuf, Option<usize>)>) {
        let rows = self.rows();
        let at = chosen.and_then(|chosen| rows.iter().position(|row| self.shown(row) == chosen));
        self.sel = at.unwrap_or(self.sel).min(rows.len().saturating_sub(1));
    }

    fn list_notes(&mut self, notes: Vec<Group>) {
        let chosen = self.chosen();
        // Those of another search go at once.
        let behind = self.documents.is_behind();
        let listed = std::mem::replace(&mut self.groups, notes);
        self.groups.extend(listed.into_iter().filter(|group| group.document && !behind));
        self.choose(chosen);
    }

    pub(super) fn list_documents(&mut self, documents: Vec<Group>) {
        let chosen = self.chosen();
        self.groups.retain(|group| !group.document);
        self.groups.extend(documents);
        self.choose(chosen);
    }

    /// The bytes of the dismissed matches of a note: they stay as they are.
    fn skipped(&self, path: &Path) -> Vec<usize> {
        self.dismissed.iter().filter(|(at, _)| at == path).map(|(_, start)| *start).collect()
    }
}

impl Shell {
    /// Ctrl+Shift+F: the panel shows the vault search, on the search of the note's bar when it has one; the
    /// keys go to its search field, all selected.
    pub(super) fn open_vault_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        self.flush(cx);
        let seed = self.pane().editor.read(cx).search(cx).filter(|swap| !swap.query.is_empty());
        if self.vault_find.is_none() {
            self.vault_find = Some(self.new_vault_find(window, cx));
        }
        let find = self.vault_find.as_mut().unwrap();
        let query = seed.as_ref().map_or_else(|| find.query.read(cx).text().to_string(), |seed| seed.query.clone());
        find.query.update(cx, |field, cx| field.set(&query, cx));
        if let Some(seed) = seed {
            find.with.update(cx, |field, cx| field.set(&seed.with, cx));
            find.options = seed.options;
        }
        window.focus(&find.query.focus_handle(cx), cx);
        self.put_tool(Mode::Search);
        self.seat_tool(Mode::Search);
        self.vault_search(cx);
        self.settle_nav(window, cx);
    }

    pub(super) fn new_vault_find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> VaultFind {
        let theme = self.theme;
        let (query, with) =
            (cx.new(|cx| Field::new("", theme, cx).scrolling()), cx.new(|cx| Field::new("", theme, cx).scrolling()));
        // Typed: searched again. Enter in the search opens the selected match; in the replacement, replaces in
        // the vault after the count. Escape gives the keys back to the note.
        let on = |replacing: bool| {
            move |this: &mut Self,
                  _: &Entity<Field>,
                  event: &FieldEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| match event {
                FieldEvent::Changed if replacing => cx.notify(),
                FieldEvent::Changed => this.vault_search(cx),
                FieldEvent::Done if replacing => this.vault_replace(None, window, cx),
                FieldEvent::Done => this.vault_open_selected(window, cx),
                FieldEvent::Cancel => window.focus(&this.pane().editor.focus_handle(cx), cx),
            }
        };
        let fields = [cx.subscribe_in(&query, window, on(false)), cx.subscribe_in(&with, window, on(true))];
        VaultFind {
            query,
            with,
            replace: false,
            options: logic::search::FindOptions::default(),
            groups: Vec::new(),
            folded: HashSet::new(),
            dismissed: HashSet::new(),
            sel: 0,
            scroll: UniformListScrollHandle::new(),
            busy: None,
            stop: Default::default(),
            asked: None,
            seen: 0,
            documents: Default::default(),
            _fields: fields,
        }
    }

    /// What the notes are: a change (saved, renamed, deleted, from outside too) searches again.
    fn notes_seen(&self) -> u64 {
        let mut hash = std::hash::DefaultHasher::new();
        for note in &self.notes {
            (&note.path, note.mtime).hash(&mut hash);
        }
        hash.finish()
    }

    /// Searches the notes in the background if the search or the notes changed; the results of the previous
    /// search stay until then.
    pub(super) fn vault_search(&mut self, cx: &mut Context<Self>) {
        let seen = self.notes_seen();
        let Some(find) = &self.vault_find else { return };
        let swap = find.swap(cx);
        self.search_documents(&swap.query, swap.options, cx);
        let Some(find) = &mut self.vault_find else { return };
        let same =
            find.asked.as_ref().is_some_and(|asked| (&asked.query, asked.options) == (&swap.query, swap.options));
        if same && find.seen == seen {
            return;
        }
        (find.asked, find.seen) = (Some(swap.clone()), seen);
        if !same {
            find.dismissed.clear();
            find.sel = 0;
        }
        find.stop.store(true, Ordering::Relaxed);
        find.stop = Arc::default();
        if swap.query.is_empty() || logic::search::broken(&swap.query, swap.options) {
            find.busy = None;
            find.list_notes(Vec::new());
            return cx.notify();
        }
        let mut notes: Vec<_> = self.notes.iter().map(|note| (note.path.clone(), note.name.clone())).collect();
        let (habits, root) = ((*self.habits).clone(), self.vault.clone().unwrap_or_default());
        let stop = find.stop.clone();
        let work = cx.background_executor().spawn(async move {
            if habits.excludes_some() {
                notes.retain(|(path, _)| !habits.excludes(&vault::rel(&root, path)));
            }
            find_in(notes, &swap, &stop)
        });
        find.busy = Some(cx.spawn(async move |this, cx| {
            let groups = work.await;
            this.update(cx, |this, cx| {
                if let Some(find) = &mut this.vault_find {
                    find.busy = None;
                    find.list_notes(groups);
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Up and down in the search field: the selected row moves, and stays in sight.
    fn vault_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(find) = &mut self.vault_find else { return };
        let last = find.rows().len().saturating_sub(1);
        find.sel = if forward { (find.sel + 1).min(last) } else { find.sel.saturating_sub(1) };
        find.scroll.scroll_to_item(find.sel, ScrollStrategy::Center);
        cx.notify();
    }

    /// Enter: a match opens its note on it, or its document; a header folds or unfolds.
    fn vault_open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.vault_find.as_ref().and_then(|find| find.rows().get(find.sel).copied()) else { return };
        self.vault_open(row, window, cx);
    }

    fn vault_open(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let Some(find) = &mut self.vault_find else { return };
        match row {
            Row::Note(g) => {
                let path = find.groups[g].path.clone();
                if !find.folded.remove(&path) {
                    find.folded.insert(path);
                }
                cx.notify();
            }
            Row::Hit(g, h) => {
                let (path, at, swap) = (find.groups[g].path.clone(), find.groups[g].starts[h], find.swap(cx));
                let document = find.groups[g].document;
                if !path.is_file() {
                    let gone = match document {
                        true => tr("This document is no longer there:", "Ce document n'est plus là :"),
                        false => tr("This note is no longer there:", "Cette note n'est plus là :"),
                    };
                    return self.say(Tone::Failed, format!("{gone} {}", vault::shown(&path)), cx);
                }
                self.open(&path, window, cx);
                // The system's reader shows it, and cannot be told the page.
                if document {
                    return;
                }
                self.pane().editor.clone().update(cx, |editor, cx| editor.show_match(&swap, at, window, cx));
            }
        }
    }

    /// A match set aside: neither listed nor replaced.
    fn vault_dismiss(&mut self, g: usize, h: usize, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.vault_find {
            let key = (find.groups[g].path.clone(), find.groups[g].starts[h]);
            find.dismissed.insert(key);
            find.sel = find.sel.min(find.rows().len().saturating_sub(1));
        }
        cx.notify();
    }

    /// Replaces from the panel: in one note at once (`only`), or in the whole vault after the count is accepted;
    /// the dismissed matches stay.
    fn vault_replace(&mut self, only: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(find) = &self.vault_find else { return };
        let swap = find.swap(cx);
        if swap.query.is_empty() {
            return;
        }
        match only {
            Some(path) => self.replace_in_note(path, swap, window, cx),
            None => self.replace_in_vault(swap, window, cx),
        }
    }

    /// The matches of this note set aside in the panel, if its results are those of this search.
    pub(super) fn set_aside(&self, path: &Path, swap: &Swap) -> Vec<usize> {
        let same = |find: &&VaultFind| {
            find.asked.as_ref().is_some_and(|asked| (&asked.query, asked.options) == (&swap.query, swap.options))
        };
        self.vault_find.as_ref().filter(same).map_or_else(Vec::new, |find| find.skipped(path))
    }
}

impl Shell {
    /// The vault search for a test: its search, the matches and notes listed, the rows, the selected row.
    #[cfg(test)]
    pub(super) fn vault_state(&self, cx: &App) -> Option<(String, usize, usize, usize, usize)> {
        let find = self.vault_find.as_ref()?;
        let (hits, notes, documents) = find.counts();
        let notes = notes + documents;
        Some((find.query.read(cx).text().to_string(), hits, notes, find.rows().len(), find.sel))
    }

    /// Where each match is, as its row says it, for a test.
    #[cfg(test)]
    pub(super) fn vault_places(&self) -> Vec<String> {
        let groups = self.vault_find.iter().flat_map(|find| &find.groups);
        groups.flat_map(|group| group.hits.iter().map(|hit| group.place(hit))).collect()
    }

    /// The match `i` of the first note as its row shows it, where it is, and the width up to its end, for a test.
    #[cfg(test)]
    pub(super) fn vault_shown(&self, i: usize, window: &Window) -> Option<(String, Range<usize>, Pixels)> {
        let group = self.vault_find.as_ref()?.groups.first()?;
        let (text, at) = self.vault_excerpt(group, group.hits.get(i)?, window);
        let wide = self.vault_wide(&text[..at.end], window);
        Some((text, at, wide))
    }

    /// The two fields of the vault search.
    pub(super) fn vault_fields(&self) -> Option<(Entity<Field>, Entity<Field>)> {
        self.vault_find.as_ref().map(|find| (find.query.clone(), find.with.clone()))
    }

    /// Case, whole words, regular expression: switched, searched again.
    fn vault_flip(&mut self, option: logic::search::FindOption, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.vault_find {
            find.options.flip(option);
        }
        self.vault_search(cx);
    }

    /// The replace line, shown or hidden; the keys go to the field that shows.
    fn vault_flip_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.vault_find {
            find.replace ^= true;
            let ready = find.replace && !find.query.read(cx).text().is_empty();
            window.focus(&if ready { &find.with } else { &find.query }.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Tab: from the search to the replacement and back, when it shows.
    fn vault_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = self.vault_find.as_ref().filter(|find| find.replace) {
            let to = if find.with.focus_handle(cx).is_focused(window) { &find.query } else { &find.with };
            window.focus(&to.focus_handle(cx), cx);
        }
    }

    /// The panel in search mode: the search and its settings on top, the count, then the matches note by note.
    pub(super) fn render_vault_find(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        // Created and searched again by `sync_docks`, before the frame.
        let Some(find) = self.vault_find.as_ref() else { return div().into_any_element() };
        let keys = |action: &dyn gpui::Action| keys::of(cx, action);
        let field = |id: &'static str, field: &Entity<Field>, hint: &'static str| {
            let (on, empty) = (field.focus_handle(cx).is_focused(window), field.read(cx).text().is_empty());
            ui::widgets::field_frame(id, field.clone(), on, empty, hint, t)
        };
        let flip = |option| cx.listener(move |this, _: &gpui::ClickEvent, _, cx| this.vault_flip(option, cx));
        let swap = find.swap(cx);
        let (hits, notes, documents) = find.counts();
        let said = if swap.query.is_empty() {
            tr(
                "Search the text of every note and document",
                "Chercher dans le texte de toutes les notes et de tous les documents",
            )
            .to_string()
        } else if logic::search::broken(&swap.query, swap.options) {
            tr("Invalid expression", "Expression invalide").to_string()
        } else if (find.busy.is_some() || find.documents.busy.is_some()) && hits == 0 {
            tr("Searching…", "Recherche…").to_string()
        } else if hits == 0 {
            tr("No results", "Aucun résultat").to_string()
        } else {
            let matches = logic::lang::plural(hits, ("match", "passage"), ("matches", "passages"));
            let in_notes = logic::lang::plural(notes, ("note", "note"), ("notes", "notes"));
            let in_documents = logic::lang::plural(documents, ("document", "document"), ("documents", "documents"));
            let mut said = format!("{hits} {matches}");
            for (count, of) in [(notes, in_notes), (documents, in_documents)].iter().filter(|(count, _)| *count > 0) {
                said += &format!(" · {count} {of}");
            }
            said
        };
        let chevron = ui::widgets::button(
            "vault-chevron",
            if find.replace { "chevron-down.svg" } else { "chevron-right.svg" },
            false,
            t,
        )
        .debug_selector(|| "vault-chevron".into())
        .tooltip(ui::widgets::tip(tr("Replace", "Remplacer"), keys(&FindReplace), t))
        .on_click(cx.listener(|this, _, window, cx| this.vault_flip_replace(window, cx)));
        // The field has its own line, the panel's full width; the chevron and the settings are under it.
        let query =
            div().flex().child(field("vault-query", &find.query, tr("Search the vault", "Chercher dans le coffre")));
        let first = div().flex().flex_wrap().items_center().gap_1().child(chevron).children(ui::widgets::find_toggles(
            ["vault-case", "vault-word", "vault-regex"],
            find.options,
            [keys(&FindCase), keys(&FindWord), keys(&FindRegex)],
            t,
            flip,
        ));
        let second = find.replace.then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(field("vault-with", &find.with, tr("Replace with", "Remplacer par")))
                .child(
                    ui::widgets::button("vault-replace-all", "replace-all.svg", false, t)
                        .debug_selector(|| "vault-replace-all".into())
                        .tooltip(ui::widgets::tip(
                            tr(
                                "Replace in every note, after showing the count",
                                "Remplacer dans toutes les notes, après en avoir montré le compte",
                            ),
                            keys(&ReplaceAll),
                            t,
                        ))
                        .on_click(cx.listener(|this, _, window, cx| this.vault_replace(None, window, cx))),
                )
        });
        let head = div()
            .flex_none()
            .px_2()
            .pt_1()
            .pb_1p5()
            .flex()
            .flex_col()
            .gap_1p5()
            .text_size(t.font_body())
            .text_color(t.text)
            .child(query)
            .child(first)
            .children(second)
            // One line, cut with an ellipsis: wrapped, the text is measured at several widths in a row and a
            // later unbounded measure reuses the narrowest result (one line per character), which made this
            // header taller than the panel in a 144 px panel and left the list no height.
            .child(
                div()
                    .debug_selector(|| "vault-count".into())
                    .px_1()
                    .truncate()
                    .text_size(t.font_small())
                    .text_color(t.soft)
                    .child(said),
            )
            .children(self.render_documents_line(cx));
        let rows = find.rows().len();
        let list = uniform_list("vault-rows", rows, cx.processor(Self::render_vault_rows))
            .track_scroll(&find.scroll)
            .flex_1()
            .min_h_0()
            .px_1();
        div()
            .debug_selector(|| "vault-find".into())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            // The keys of the note's find bar: settings, Tab, replace all; the arrows walk the results.
            .key_context(crate::ui::keys::context::FIND)
            .on_action(cx.listener(|this, _: &Find, window, cx| this.open_vault_find(window, cx)))
            .on_action(cx.listener(|this, _: &FindReplace, window, cx| this.vault_flip_replace(window, cx)))
            .on_action(cx.listener(|this, _: &FindCase, _, cx| this.vault_flip(logic::search::FindOption::Case, cx)))
            .on_action(cx.listener(|this, _: &FindWord, _, cx| this.vault_flip(logic::search::FindOption::Word, cx)))
            .on_action(cx.listener(|this, _: &FindRegex, _, cx| this.vault_flip(logic::search::FindOption::Regex, cx)))
            .on_action(cx.listener(|this, _: &FindSwitch, window, cx| this.vault_switch(window, cx)))
            .on_action(cx.listener(|this, _: &palette::Prev, _, cx| this.vault_step(false, cx)))
            .on_action(cx.listener(|this, _: &palette::Next, _, cx| this.vault_step(true, cx)))
            .on_action(cx.listener(|this, _: &ReplaceAll, window, cx| this.vault_replace(None, window, cx)))
            .on_action(cx.listener(|this, _: &ReplaceInVault, window, cx| this.vault_replace(None, window, cx)))
            .child(head)
            .child(list)
            .into_any_element()
    }

    /// The width of `text` in a row of the results.
    fn vault_wide(&self, text: &str, window: &Window) -> Pixels {
        let run = TextRun {
            len: text.len(),
            font: gpui::font(self.theme.sans),
            color: self.theme.text,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(text.to_string().into(), self.theme.px(HIT_TEXT), &[run], None).width
    }

    /// The line of a match as its row shows it, and where the match is in it: what is ahead gives way until the match
    /// is whole, if it can be.
    fn vault_excerpt(&self, group: &Group, hit: &Hit, window: &Window) -> (String, Range<usize>) {
        let t = self.theme;
        // Around the text: the margins, the line number (a digit is about 6.6 px), the button, the gaps between them.
        let number = (group.place(hit).len() as f32 * 6.7).max(22.);
        let room = self.split_width() - t.px(AROUND_HIT + number);
        // A match longer than any row is not measured: it starts as far left as it can.
        let mut before = if hit.at.len() > 400 { 3 } else { 40 };
        loop {
            let (text, at) = logic::search::excerpt(&group.lines, hit, before);
            if before <= 3 || self.vault_wide(&text[..at.end], window) <= room {
                return (text, at);
            }
            before = (before * 7 / 8).max(3);
        }
    }

    /// The rows in sight: a note's header (folds it; with the replace line, a button replaces in it), or a match:
    /// its line number, its line with the match marked, a button that sets it aside.
    fn render_vault_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let t = self.theme;
        let Some(find) = &self.vault_find else { return Vec::new() };
        // ponytail: the rows are listed again for each frame, linear in the matches; kept if a search of a
        // common letter over thousands of notes ever makes scrolling slow.
        let rows = find.rows();
        let mut out = Vec::new();
        for i in range {
            let Some(&row) = rows.get(i) else { break };
            let chosen = i == find.sel;
            let element = match row {
                Row::Note(g) => {
                    let group = &find.groups[g];
                    let path = group.path.clone();
                    ui::widgets::group_header(
                        ("vault-note", i),
                        group.name.clone(),
                        find.kept(group).count(),
                        find.folded.contains(&group.path),
                        t,
                    )
                    .debug_selector(move || format!("vault-row-{i}"))
                    .when(chosen, |d| d.bg(t.code_bg))
                    .when(group.document, |d| {
                        let document = path.clone();
                        d.child(
                            ui::widgets::button(("vault-document-note", i), "i-book.svg", false, t)
                                .debug_selector(move || format!("vault-document-note-{i}"))
                                .tooltip(ui::widgets::tip(tr("Open its note", "Ouvrir sa note"), String::new(), t))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.open_note_of(&document, window, cx);
                                })),
                        )
                    })
                    .when(find.replace && !group.document, |d| {
                        d.child(
                            ui::widgets::button(("vault-note-replace", i), "replace-all.svg", false, t)
                                .debug_selector(move || format!("vault-note-replace-{i}"))
                                .tooltip(ui::widgets::tip(
                                    tr("Replace in this note", "Remplacer dans cette note"),
                                    String::new(),
                                    t,
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.vault_replace(Some(path.clone()), window, cx);
                                })),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.vault_open(row, window, cx)))
                    .into_any_element()
                }
                Row::Hit(g, h) => {
                    let (group, hit) = (&find.groups[g], &find.groups[g].hits[h]);
                    let (text, at) = self.vault_excerpt(group, hit, window);
                    let marked = StyledText::new(text).with_highlights([(
                        at,
                        HighlightStyle { background_color: Some(t.selection), ..Default::default() },
                    )]);
                    div()
                        .id(("vault-hit", i))
                        .debug_selector(move || format!("vault-row-{i}"))
                        .group("vault-hit")
                        .w_full()
                        .overflow_hidden()
                        .h(t.px(nav::ROW))
                        .pl(t.px(22.))
                        .pr_1()
                        .flex()
                        .items_center()
                        .gap_2()
                        .rounded(t.small())
                        .cursor_pointer()
                        .text_size(t.px(HIT_TEXT))
                        .hover(|s| s.bg(t.hover))
                        .when(chosen, |d| d.bg(t.code_bg))
                        .child(
                            div()
                                .flex_none()
                                .min_w(t.px(22.))
                                .font_family(t.mono)
                                .text_size(t.px(11.))
                                .text_color(t.soft)
                                .child(group.place(hit)),
                        )
                        .child(
                            div()
                                .debug_selector(move || format!("vault-text-{i}"))
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_color(t.text)
                                .child(marked),
                        )
                        .child(
                            ui::widgets::button(("vault-dismiss", i), "close.svg", false, t)
                                .debug_selector(move || format!("vault-dismiss-{i}"))
                                .when(!chosen, |d| d.opacity(0.).group_hover("vault-hit", |s| s.opacity(1.)))
                                .tooltip(ui::widgets::tip(
                                    tr("Set this match aside", "Écarter ce passage"),
                                    String::new(),
                                    t,
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.vault_dismiss(g, h, cx);
                                })),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| this.vault_open(row, window, cx)))
                        .into_any_element()
                }
            };
            out.push(element);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_keeps_only_the_lines_found() {
        let text = "no\nan ox and an ox\nno\n  the ox\n";
        let swap = Swap { query: "ox".into(), with: String::new(), options: Default::default() };
        let group = Group::new(PathBuf::new(), String::new(), text, logic::search::hits(text, &swap));
        assert_eq!(group.lines, "an ox and an ox  the ox");
        assert_eq!(group.starts, [6, 16, 28]);
        let shown: Vec<_> = group.hits.iter().map(|hit| logic::search::excerpt(&group.lines, hit, 20)).collect();
        assert_eq!(shown[1], ("an ox and an ox".to_string(), 13..15));
        assert_eq!((shown[2].0.as_str(), group.hits[2].line), ("the ox", 4));
    }
}
