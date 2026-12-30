//! The health of the library, as a page: what the check found, by kind, each line with what puts it right
//! (`library_health_rows.rs`). It is looked at again while the page is open, whenever the vault or the settings
//! change; nothing is written but by its buttons.

use std::collections::HashSet;

use ::library::{
    health::{Commands, HealthReport, problem_count},
    maintenance::{check, write_report},
    settings::Settings,
    traits::LibraryError,
};
use gpui::{AnyElement, Div, Stateful};
use logic::lang::{number, plural};

use super::{
    health::HealthPage,
    library_health_rows::{Act, Section, sections},
    *,
};
use crate::ui::{
    keys::context,
    theme::Theme,
    widgets::{group_header, page_head, pill},
};
use library_jobs::Finished;

/// Lines drawn of each kind. The report saved as a note has them all.
const SHOWN: usize = 200;

/// What the page of the library holds, beside what every health page does.
#[derive(Default)]
pub(super) struct LibraryHealth {
    pub(super) report: Option<Arc<HealthReport>>,
    fault: Option<String>,
    folded: HashSet<&'static str>,
    /// The state of the index and the settings it was looked at in.
    of: Option<(u64, Arc<Settings>)>,
    looking: bool,
}

pub(super) fn title() -> &'static str {
    tr("Library health", "Santé de la bibliothèque")
}

/// A button of the page, reached with Tab. The caller adds the click.
fn act(id: String, label: String, main: bool, t: Theme) -> Stateful<Div> {
    let name = gpui::SharedString::from(id.clone());
    pill(t, main)
        .id(name)
        .debug_selector(move || id)
        .h(t.px(if main { 26. } else { 22. }))
        .flex_none()
        .border_1()
        .border_color(if main { gpui::transparent_black() } else { t.border })
        .when(!main, |d| d.text_size(t.font_small()).hover(|s| s.bg(t.hover).text_color(t.text)))
        .tab_index(0)
        .key_context(context::BUTTON)
        .focus(move |s| s.border_color(if main { t.text } else { t.accent }))
        .cursor_pointer()
        .child(label)
}

impl Shell {
    /// Opens the page, or brings back the tab that shows it.
    pub(super) fn open_library_health(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shelf_or_say(cx).is_none() {
            return;
        }
        self.nav.give_note_room();
        self.flush(cx);
        match self.panes.iter().position(|pane| pane.health().is_some_and(|page| page.library.is_some())) {
            Some(tab) => {
                self.focus_pane(tab, window, cx);
                if let Some(page) = self.library_page() {
                    page.of = None;
                }
            }
            None => {
                self.fresh_tab(window, cx);
                let page = HealthPage {
                    found: None,
                    folded: HashSet::new(),
                    focus: cx.focus_handle(),
                    scroll: Default::default(),
                    library: Some(LibraryHealth::default()),
                };
                window.focus(&page.focus, cx);
                self.pane_mut().peek = false;
                self.pane_mut().set_cover(Cover::Health(page));
            }
        }
        self.check_library(cx);
        cx.notify();
    }

    fn library_page(&mut self) -> Option<&mut LibraryHealth> {
        self.panes.iter_mut().find_map(|pane| pane.health_mut()?.library.as_mut())
    }

    /// Looks again if the page is open and the vault or the settings changed. One look at a time.
    pub(super) fn check_library(&mut self, cx: &mut Context<Self>) {
        let (state, Some(shelf)) = (self.indexing.state, self.library.shelf.clone()) else { return };
        let settings = shelf.library.settings();
        let Some(page) = self.library_page() else { return };
        let seen = page.of.as_ref().is_some_and(|of| of.0 == state && Arc::ptr_eq(&of.1, &settings));
        if page.looking || seen {
            return;
        }
        (page.looking, page.of, page.fault) = (true, Some((state, settings)), None);
        let own = shelf.clone();
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { check(&own.library) }).await;
            this.update(cx, |this, cx| {
                let same = this.is_library(&shelf);
                let Some(page) = this.library_page() else { return };
                page.looking = false;
                if same {
                    match found {
                        Ok(report) => (page.report, page.fault) = (Some(Arc::new(report)), None),
                        Err(why) => page.fault = Some(why.to_string()),
                    }
                    // What changed meanwhile.
                    this.check_library(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn act_on_library(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        match act {
            Act::Open(file) => self.open(&shelf.index().vault().absolute(&file), window, cx),
            Act::Complete(note) => self.run_batch(vec![note], ::library::batch::BatchAction::Complete, window, cx),
            Act::Citekey(note) => self.new_citekey(note, window, cx),
            Act::Rename(note, name) => self.rename_source(note, name, window, cx),
            Act::Repair(note) => self.repair_links(Some(note), window, cx),
            Act::Refresh(note) => self.refresh_note(note, window, cx),
            Act::Merge(group) => self.merge_group(group, false, window, cx),
            Act::Status(note, now) => {
                self.batch_edit(library_batch::Aim::Notes(vec![note]), Some(&now), window, cx);
            }
        }
    }

    /// The report as a note, beside the references folder, over the last one.
    fn save_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(report) = self.library_page().and_then(|page| page.report.clone()) else { return };
        // The last report may be open.
        if !self.ready_for_library(None, cx) {
            return;
        }
        self.start_whole_job(
            tr("Writing the report", "Écriture du rapport"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let commands = Commands {
                        check: command_table::label::<CheckLibraryHealth>(),
                        relink: command_table::label::<RepairAttachments>(),
                        review: command_table::label::<ReviewDuplicates>(),
                        merge_current: command_table::label::<MergeDuplicates>(),
                    };
                    write_report(&*shelf.library.exclusive().await?, &report, commands)
                })
            },
            |_, done, _, _| match done {
                Ok(note) => {
                    let said = format!("{} {}", tr("Report written:", "Rapport écrit :"), note.stem());
                    Some(Finished { open: Some(note), ..Finished::said(Tone::Done, said) })
                }
                Err(LibraryError::Cancelled) => None,
                Err(why) => Some(Finished::said(Tone::Failed, why.to_string())),
            },
        );
    }

    fn fold_library(&mut self, name: &'static str, cx: &mut Context<Self>) {
        if let Some(page) = self.library_page()
            && !page.folded.remove(name)
        {
            page.folded.insert(name);
        }
        cx.notify();
    }

    fn library_section(&self, section: Section, folded: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let (key, count) = (section.key, section.rows.len());
        let head = group_header(key, section.name, count, folded, t)
            .debug_selector(move || format!("library-health-{key}"))
            .mt_3()
            .on_click(cx.listener(move |this, _, _, cx| this.fold_library(key, cx)));
        let mut rows = Vec::new();
        for (at, row) in section.rows.into_iter().take(if folded { 0 } else { SHOWN }).enumerate() {
            let acts = row.acts.into_iter().enumerate().map(|(nth, (label, what))| {
                act(format!("library-health-{key}-{at}-{nth}"), label, false, t)
                    .on_click(cx.listener(move |this, _, window, cx| this.act_on_library(what.clone(), window, cx)))
            });
            let acts: Vec<_> = acts.collect();
            let row = div()
                .pl(t.px(22.))
                .py(t.px(3.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .rounded(t.small())
                .hover(|s| s.bg(t.hover))
                .child(div().min_w_0().max_w_full().truncate().text_color(t.text).child(row.text))
                .children(acts);
            rows.push(row);
        }
        let hidden = count.saturating_sub(SHOWN);
        let more = (hidden > 0 && !folded).then(|| {
            let said = format!("… {} {}", number(hidden), tr("more", "de plus"));
            div().pl(t.px(22.)).py_1().text_color(t.soft).child(said)
        });
        div().flex().flex_col().child(head).children(rows).children(more)
    }

    pub(super) fn render_library_health(&self, page: &HealthPage, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let Some(library) = &page.library else { return div().into_any_element() };
        let report = library.report.as_deref();
        let problems = report.map_or(0, problem_count);
        let summary = match report {
            None if library.fault.is_some() => tr("could not be checked", "n'a pas pu être vérifiée").to_string(),
            None => tr("Looking…", "Recherche…").to_string(),
            Some(_) if problems == 0 => tr("nothing to fix", "rien à corriger").to_string(),
            Some(_) => format!("{} {}", number(problems), tr("to look at", "à examiner")),
        };
        let checked = report.map(|report| {
            let notes = plural(
                report.checked,
                ("reference checked.", "référence vérifiée."),
                ("references checked.", "références vérifiées."),
            );
            let safe = tr("Nothing is changed before you ask.", "Rien n'est modifié sans votre demande.");
            format!("{} {notes} {safe}", number(report.checked))
        });
        let repairs = report.map_or(0, |report| report.repairs.len());
        let repair = (repairs > 0).then(|| {
            let label = format!("{} ({})", tr("Repair the attachments", "Réparer les pièces jointes"), number(repairs));
            act("library-health-repair".into(), label, true, t)
                .on_click(cx.listener(|this, _, window, cx| this.repair_links(None, window, cx)))
        });
        let save = report.map(|_| {
            act("library-health-save".into(), tr("Save as a note", "Enregistrer en note").into(), false, t)
                .h(t.px(26.))
                .on_click(cx.listener(|this, _, window, cx| this.save_report(window, cx)))
        });
        let again = library.fault.is_some().then(|| {
            act("library-health-again".into(), tr("Check again", "Vérifier de nouveau").into(), true, t).on_click(
                cx.listener(|this, _, _, cx| {
                    if let Some(page) = this.library_page() {
                        page.of = None;
                    }
                    this.check_library(cx);
                    cx.notify();
                }),
            )
        });
        let mut body = Vec::new();
        for section in report.map(sections).unwrap_or_default() {
            let folded = library.folded.contains(section.key);
            body.push(self.library_section(section, folded, cx));
        }
        let healthy = report.is_some() && problems == 0;
        div()
            .id("library-health")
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
            .children(library.fault.clone().map(|why| div().pb_2().child(why)))
            .children(checked.map(|line| div().text_color(t.soft).pb_2().child(line)))
            .child(div().flex().gap_2().children(again).children(repair).children(save))
            .children(body)
            .when(healthy, |d| {
                let well = tr(
                    "Nothing to fix: the library is in good health",
                    "Rien à corriger : la bibliothèque est en bonne santé",
                );
                d.child(
                    div()
                        .debug_selector(|| "library-health-empty".into())
                        .py_6()
                        .text_center()
                        .text_color(t.soft)
                        .child(well),
                )
            })
            .into_any_element()
    }
}
