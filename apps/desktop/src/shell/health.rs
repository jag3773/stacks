use std::collections::HashSet;

use gpui::{AnyElement, Context, FocusHandle, Window, div, prelude::*};

use crate::ui::widgets::{group_header, page_head, pill};
use logic::health::{self, File, FileKind, Finding, Kind};
use logic::lang::{quoted, tr};
use store::vault;

use super::*;

const SHOWN: usize = 200;

pub(super) struct HealthPage {
    pub(super) found: Option<Vec<Finding>>,
    pub(super) folded: HashSet<Kind>,
    pub(super) focus: FocusHandle,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) library: Option<library_health::LibraryHealth>,
}

fn title() -> &'static str {
    tr("Vault health", "Santé du coffre")
}

#[derive(Default)]
pub(super) struct Dot {
    of: Option<PathBuf>,
    seen: Option<usize>,
    counted: Option<(indexing::Shown, usize)>,
    running: bool,
}

impl Dot {
    pub(super) fn is_lit(&self) -> bool {
        self.counted.zip(self.seen).is_some_and(|((_, broken), seen)| broken > seen)
    }
}

impl HealthPage {
    pub(super) fn title(&self) -> &'static str {
        if self.library.is_some() { library_health::title() } else { title() }
    }

    fn is_of_vault(&self) -> bool {
        self.library.is_none()
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::BrokenLink => tr("Broken links", "Liens cassés"),
        Kind::TemplateLink => tr("Links to a template", "Liens vers un modèle"),
        Kind::SameName => tr("Same name in several notes", "Même nom dans plusieurs notes"),
        Kind::Conflict => tr("Sync conflict copies", "Copies de conflit de synchronisation"),
        Kind::BadFrontMatter => tr("Unreadable front matter", "En-tête illisible"),
        Kind::Empty => tr("Empty notes", "Notes vides"),
        Kind::Unused => tr("Unused pictures and attachments", "Images et pièces jointes inutilisées"),
        Kind::Heavy => tr("Heavy pictures", "Images lourdes"),
        Kind::Orphan => tr("Orphan notes (no link in or out)", "Notes orphelines (aucun lien entrant ni sortant)"),
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} {}", bytes as f64 / (1024. * 1024.), tr("MB", "Mo"))
}

#[derive(Clone)]
enum Fix {
    Open(PathBuf, usize),
    Create(String),
    Relink(PathBuf, String, String),
    Unbracket(PathBuf, usize, String),
    Trash(PathBuf),
    Rename(PathBuf),
    Compare(PathBuf, PathBuf),
    KeepCopy(PathBuf, PathBuf),
    Folder(PathBuf),
    Graph(PathBuf),
}

impl Shell {
    pub(super) fn open_health(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        self.nav.give_note_room();
        self.flush(cx);
        match self.panes.iter().position(|pane| pane.health().is_some_and(HealthPage::is_of_vault)) {
            Some(tab) => self.focus_pane(tab, window, cx),
            None => {
                self.fresh_tab(window, cx);
                let page = HealthPage {
                    found: None,
                    folded: HashSet::new(),
                    focus: cx.focus_handle(),
                    scroll: Default::default(),
                    library: None,
                };
                window.focus(&page.focus, cx);
                self.pane_mut().peek = false;
                self.pane_mut().set_cover(Cover::Health(page));
            }
        }
        self.health_stale = true;
        self.refresh_health(cx);
        cx.notify();
    }

    pub(super) fn refresh_health(&mut self, cx: &mut Context<Self>) {
        if !self.health_stale
            || self.health_running
            || !self.panes.iter().any(|pane| pane.health().is_some_and(HealthPage::is_of_vault))
        {
            return;
        }
        let Some(root) = self.vault.clone() else { return };
        (self.health_stale, self.health_running) = (false, true);
        let (notes, images, dirs) = (self.notes.clone(), self.images.clone(), self.dirs.clone());
        let (scanned, shown) = (root.clone(), self.indexing.shown);
        cx.spawn(async move |this, cx| {
            let (found, broken) =
                cx.background_executor().spawn(async move { scan(&scanned, &with_text(notes), &images, &dirs) }).await;
            this.update(cx, |this, cx| {
                this.health_running = false;
                if this.vault.as_ref() != Some(&root) {
                    return;
                }
                this.health_dot.seen = Some(broken);
                this.health_dot.counted = Some((shown, broken));
                for pane in &mut this.panes {
                    if let Some(page) = pane.health_mut().filter(|page| page.is_of_vault()) {
                        page.found = Some(found.clone());
                    }
                }
                this.refresh_health(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn health_dot(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(root) = self.vault.clone() else { return false };
        if self.health_dot.of.as_ref() != Some(&root) {
            self.health_dot = Dot { of: Some(root.clone()), ..Dot::default() };
        }
        let shown = self.indexing.shown;
        if self.health_dot.running || self.health_dot.counted.is_some_and(|(of, _)| of == shown) {
            return self.health_dot.is_lit();
        }
        self.health_dot.running = true;
        let (notes, images, dirs) = (self.notes.clone(), self.images.clone(), self.dirs.clone());
        let counted = root.clone();
        cx.spawn(async move |this, cx| {
            let broken =
                cx.background_executor().spawn(async move { broken_count(&counted, &notes, &images, &dirs) }).await;
            this.update(cx, |this, cx| {
                let dot = &mut this.health_dot;
                if dot.of.as_ref() != Some(&root) {
                    return;
                }
                dot.running = false;
                dot.seen = Some(dot.seen.map_or(broken, |seen| seen.min(broken)));
                dot.counted = Some((shown, broken));
                if let Some(palette) = this.palette.clone() {
                    let dot = this.health_dot(cx).then(<crate::actions::VaultHealth as gpui::Action>::name_for_type);
                    palette.update(cx, |palette, cx| palette.set_dot(dot, cx));
                }
            })
            .ok();
        })
        .detach();
        self.health_dot.is_lit()
    }

    #[cfg(test)]
    pub(super) fn health_found(&self) -> Option<&[Finding]> {
        self.pane().health()?.found.as_deref()
    }

    fn open_row(&mut self, path: &Path, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.open(path, window, cx);
        if row > 0 && self.pane().path.as_deref() == Some(path) {
            let at = self.pane().editor.read(cx).text().split_inclusive('\n').take(row).map(str::len).sum();
            self.pane().editor.update(cx, |e, cx| e.jump(at, true, cx));
        }
    }

    fn fix_note(&mut self, path: &Path, change: impl Fn(&str) -> Option<String>, cx: &mut Context<Self>) -> bool {
        if let Some(tab) = self.panes.iter().position(|pane| pane.path.as_deref() == Some(path)) {
            return self.in_pane(tab, |this| {
                this.keep_card(cx);
                let editor = this.pane().editor.clone();
                let Some(text) = change(editor.read(cx).text()) else { return false };
                editor.update(cx, |e, cx| e.rewrite(&text, cx));
                this.pane_mut().dirty = true;
                this.flush_one(cx)
            });
        }
        let Ok(old) = fs::read_to_string(path) else { return false };
        let Some(text) = change(&old) else { return false };
        if let Err(e) = vault::rewrite(path, &old, &text) {
            self.fail(tr("Not rewritten", "Non réécrite"), path, e, cx);
            return false;
        }
        self.note_rewritten(path, &text);
        true
    }

    fn fix_all(&mut self, cx: &mut Context<Self>) {
        let Some(found) = self.pane().health().and_then(|page| page.found.clone()) else { return };
        let (mut links, mut notes) = (0, 0);
        for (path, pairs) in health::safe_relinks(&found) {
            if self.fix_note(&path, |text| health::apply_relinks(text, &pairs), cx) {
                (links, notes) = (links + pairs.len(), notes + 1);
            }
        }
        self.graph_changed(cx);
        self.say(
            Tone::Done,
            format!(
                "{} {links} · {} {notes}",
                tr("Links relinked:", "Liens corrigés :"),
                tr("notes rewritten:", "notes réécrites :")
            ),
            cx,
        );
    }

    fn apply_fix(&mut self, fix: Fix, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        match fix {
            Fix::Open(path, row) => self.open_row(&path, row, window, cx),
            Fix::Create(name) => self.open_wiki(&name, window, cx),
            Fix::Relink(path, old, new) => {
                if self.fix_note(&path, |text| markdown::relink(text, &old, &new), cx) {
                    self.graph_changed(cx);
                }
            }
            Fix::Unbracket(path, row, target) => {
                if self.fix_note(&path, |text| health::unbracket(text, row, &target), cx) {
                    self.graph_changed(cx);
                }
            }
            Fix::Trash(path) => self.trash(&root, &path, cx),
            Fix::Rename(path) => self.menu_do(nav::Do::Rename, Some(path), window, cx),
            Fix::Compare(original, copy) => {
                self.open(&original, window, cx);
                self.open_aside(&copy, window, cx);
            }
            Fix::KeepCopy(original, copy) => {
                self.trash(&root, &original, cx);
                if !original.exists() {
                    self.toasts.retain(|t| !matches!(&t.undo, Some(Undo::PutBack(_, to)) if *to == original));
                    self.flush(cx);
                    match vault::rename(&copy, &original) {
                        Ok(()) => {
                            self.relocate(&copy, &original, true, cx);
                            self.nav.reveal(&original);
                            let name = original.file_name().unwrap_or_default().to_string_lossy().into_owned();
                            let said = tr(
                                "Copy kept; the original is in the trash, to restore under another name if needed:",
                                "Copie gardée ; l'original est dans la corbeille, à restaurer sous un autre nom au besoin :",
                            );
                            self.say(Tone::Done, format!("{said} {}", quoted(name)), cx);
                        }
                        Err(e) => self.fail(tr("Not renamed", "Renommage impossible"), &copy, e, cx),
                    }
                }
            }
            Fix::Folder(path) => {
                if let Some(dir) = path.parent() {
                    #[cfg(test)]
                    self.opened.push(dir.to_path_buf());
                    #[cfg(not(test))]
                    cx.open_with_system(dir);
                }
            }
            Fix::Graph(path) => {
                self.nav.set_sel(Some(path));
                self.show_nav(Mode::Graph, false, window, cx);
            }
        }
        cx.notify();
    }

    fn fold_health(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if let Some(page) = self.pane_mut().health_mut()
            && !page.folded.remove(&kind)
        {
            page.folded.insert(kind);
        }
        cx.notify();
    }

    fn shown_path(&self, path: &Path) -> String {
        let rel = self.vault.as_deref().and_then(|root| path.strip_prefix(root).ok()).unwrap_or(path);
        rel.to_string_lossy().replace('\\', "/")
    }

    fn row_of(&self, finding: &Finding) -> (String, Vec<(String, Fix)>) {
        let open = || tr("Open", "Ouvrir").to_string();
        let trash = || tr("Move to the trash", "Mettre à la corbeille").to_string();
        let name = |path: &Path| vault::stem(path);
        match finding {
            Finding::BrokenLink { note, row, target, closest } => {
                let mut fixes = vec![(open(), Fix::Open(note.clone(), *row))];
                let what = format!("{} · [[{target}]] · {} {}", name(note), tr("line", "ligne"), row + 1);
                if logic::files::is_image(Path::new(target)) {
                    return (what, fixes);
                }
                fixes.push((format!("{} {}", tr("Create", "Créer"), quoted(target)), Fix::Create(target.clone())));
                fixes.extend(closest.iter().take(3).map(|near| {
                    (
                        format!("{} {}", tr("Relink to", "Relier à"), quoted(near)),
                        Fix::Relink(note.clone(), target.clone(), near.clone()),
                    )
                }));
                fixes.push((
                    tr("Remove the brackets", "Retirer les crochets").to_string(),
                    Fix::Unbracket(note.clone(), *row, target.clone()),
                ));
                (what, fixes)
            }
            Finding::TemplateLink { note, row, target, template } => (
                format!("{} · [[{target}]] · {} {}", name(note), tr("line", "ligne"), row + 1),
                vec![
                    (open(), Fix::Open(note.clone(), *row)),
                    (tr("Open the template", "Ouvrir le modèle").to_string(), Fix::Open(template.clone(), 0)),
                ],
            ),
            Finding::SameName { name, notes } => {
                let mut fixes = Vec::new();
                for path in notes {
                    let shown = self.shown_path(path);
                    fixes.push((format!("{} {shown}", tr("Open", "Ouvrir")), Fix::Open(path.clone(), 0)));
                    fixes.push((format!("{} {shown}", tr("Rename", "Renommer")), Fix::Rename(path.clone())));
                }
                (
                    format!(
                        "{} · {}",
                        quoted(name),
                        notes.iter().map(|p| self.shown_path(p)).collect::<Vec<_>>().join(", ")
                    ),
                    fixes,
                )
            }
            Finding::Conflict { copy, original: Some(original) } => (
                self.shown_path(copy),
                vec![
                    (
                        tr("Compare side by side", "Comparer côte à côte").to_string(),
                        Fix::Compare(original.clone(), copy.clone()),
                    ),
                    (
                        tr("Keep this copy", "Garder cette copie").to_string(),
                        Fix::KeepCopy(original.clone(), copy.clone()),
                    ),
                    (tr("Keep the original", "Garder l'original").to_string(), Fix::Trash(copy.clone())),
                ],
            ),
            Finding::Conflict { copy, original: None } => {
                (self.shown_path(copy), vec![(open(), Fix::Open(copy.clone(), 0)), (trash(), Fix::Trash(copy.clone()))])
            }
            Finding::BadFrontMatter { note, row } => (
                format!("{} · {} {}", name(note), tr("line", "ligne"), row + 1),
                vec![(open(), Fix::Open(note.clone(), *row))],
            ),
            Finding::Empty { note } => {
                (self.shown_path(note), vec![(open(), Fix::Open(note.clone(), 0)), (trash(), Fix::Trash(note.clone()))])
            }
            Finding::Unused { path } => {
                (self.shown_path(path), vec![(open(), Fix::Open(path.clone(), 0)), (trash(), Fix::Trash(path.clone()))])
            }
            Finding::Heavy { path, bytes } => (
                format!("{} · {}", self.shown_path(path), megabytes(*bytes)),
                vec![
                    (open(), Fix::Open(path.clone(), 0)),
                    (tr("Show the folder", "Montrer le dossier").to_string(), Fix::Folder(path.clone())),
                ],
            ),
            Finding::Orphan { note } => (
                self.shown_path(note),
                vec![
                    (open(), Fix::Open(note.clone(), 0)),
                    (tr("Show in the graph", "Montrer dans le graphe").to_string(), Fix::Graph(note.clone())),
                ],
            ),
        }
    }

    pub(super) fn render_health(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let Some(page) = self.pane().health() else {
            return div().into_any_element();
        };
        if page.library.is_some() {
            return self.render_library_health(page, cx);
        }
        let found = page.found.as_deref().unwrap_or_default();
        let summary = match &page.found {
            None => tr("Looking…", "Recherche…").to_string(),
            Some(_) if found.is_empty() => tr("nothing to fix", "rien à corriger").to_string(),
            Some(_) => format!("{} {}", found.len(), tr("to look at", "à examiner")),
        };
        let safe = health::safe_relinks(found).iter().map(|(_, pairs)| pairs.len()).sum::<usize>();
        let fix_all = pill(t, true)
            .id("health-fix-all")
            .debug_selector(|| "health-fix-all".into())
            .h(t.px(26.))
            .cursor_pointer()
            .child(format!(
                "{} ({safe})",
                tr("Fix all: relink to the only close name", "Tout corriger : relier au seul nom proche")
            ))
            .on_click(cx.listener(|this, _, _, cx| this.fix_all(cx)));
        let mut body: Vec<AnyElement> = Vec::new();
        for (kind, count) in health::counts(found) {
            let key = format!("{kind:?}");
            let folded = page.folded.contains(&kind);
            body.push(
                group_header(("health-kind", kind as usize), kind_name(kind), count, folded, t)
                    .debug_selector({
                        let key = key.clone();
                        move || format!("health-kind-{key}")
                    })
                    .mt_3()
                    .on_click(cx.listener(move |this, _, _, cx| this.fold_health(kind, cx)))
                    .into_any_element(),
            );
            if folded {
                continue;
            }
            for (i, finding) in found.iter().filter(|f| f.kind() == kind).take(SHOWN).enumerate() {
                let (label, fixes) = self.row_of(finding);
                let buttons = fixes.into_iter().enumerate().map(|(j, (said, fix))| {
                    let key = key.clone();
                    pill(t, false)
                        .id(("health-fix", (kind as usize) * 1_000_000 + i * 100 + j))
                        .debug_selector(move || format!("health-fix-{key}-{i}-{j}"))
                        .h(t.px(22.))
                        .flex_none()
                        .border_1()
                        .border_color(t.border)
                        .text_size(t.px(12.))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover).text_color(t.text))
                        .child(said)
                        .on_click(cx.listener(move |this, _, window, cx| this.apply_fix(fix.clone(), window, cx)))
                });
                let key = key.clone();
                body.push(
                    div()
                        .debug_selector(move || format!("health-row-{key}-{i}"))
                        .pl(t.px(22.))
                        .py(t.px(3.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .rounded(t.small())
                        .hover(|s| s.bg(t.hover))
                        .child(div().min_w_0().max_w_full().truncate().text_color(t.text).child(label))
                        .children(buttons)
                        .into_any_element(),
                );
            }
            if count > SHOWN {
                body.push(
                    div()
                        .pl(t.px(22.))
                        .py_1()
                        .text_color(t.soft)
                        .child(format!("… {} {}", count - SHOWN, tr("more", "de plus")))
                        .into_any_element(),
                );
            }
        }
        let empty = page.found.is_some() && found.is_empty();
        div()
            .id("health")
            .track_focus(&page.focus)
            .size_full()
            .pt(t.px(48.))
            .px_6()
            .pb_4()
            .text_size(t.px(13.))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&page.scroll)
            .child(page_head(t, "health", 22., title().to_string(), summary).pb_2())
            .child(div().text_color(t.soft).pb_2().child(tr(
                "Nothing is deleted: what you remove goes to the vault's trash, and a rename rewrites the links.",
                "Rien n'est supprimé : ce que vous retirez va dans la corbeille du coffre, et un renommage réécrit les liens.",
            )))
            .when(safe > 0, |d| d.child(div().flex().child(fix_all)))
            .children(body)
            .when(empty, |d| {
                d.child(div().debug_selector(|| "health-empty".into()).py_6().text_center().text_color(t.soft).child(tr("Nothing to fix: the vault is in good health", "Rien à corriger : le coffre est en bonne santé")))
            })
            .into_any_element()
    }
}

fn kind_of(path: &Path, read: bool) -> FileKind {
    let diagram = || {
        path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
            && fs::read_to_string(path).is_ok_and(|text| Diagram::from_svg(&text).is_some() || Diagram::newer(&text))
    };
    if vault::is_table(path) || vault::is_base(path) || (read && diagram()) {
        FileKind::Document
    } else if vault::is_image(path) {
        FileKind::Picture
    } else {
        FileKind::Attachment
    }
}

fn link_dirs(root: &Path, dirs: &[PathBuf]) -> Vec<PathBuf> {
    dirs.iter().filter(|dir| !vault::in_templates(root, &dir.join("x"))).cloned().collect()
}

fn broken_count(root: &Path, notes: &[Note], images: &[PathBuf], dirs: &[PathBuf]) -> usize {
    let files: Vec<File> =
        images.iter().map(|path| File { path: path.clone(), bytes: 0, kind: kind_of(path, false) }).collect();
    let template = |n: &Note| vault::in_templates(root, &n.path);
    health::broken_count(&health::Vault { notes, files: &files, dirs: &link_dirs(root, dirs), template: &template })
}

fn with_text(notes: Vec<Note>) -> Vec<Note> {
    let read = |note: Note| Note { body: fs::read_to_string(&note.path).ok().map(Arc::from), ..note };
    notes.into_iter().map(read).collect()
}

fn scan(root: &Path, notes: &[Note], images: &[PathBuf], dirs: &[PathBuf]) -> (Vec<Finding>, usize) {
    let files: Vec<File> = images
        .iter()
        .map(|path| File {
            path: path.clone(),
            bytes: fs::metadata(path).map_or(0, |m| m.len()),
            kind: kind_of(path, true),
        })
        .collect();
    let template = |n: &Note| vault::in_templates(root, &n.path);
    let found =
        health::scan(&health::Vault { notes, files: &files, dirs: &link_dirs(root, dirs), template: &template });
    (found, broken_count(root, notes, images, dirs))
}
