mod bases;
mod blocks;
mod boards;
mod csv;
mod cursors_comments;
mod dates_lists;
mod diagrams;
mod diagrams_behaviour;
mod embeds;
mod files;
mod find_mouse;
mod git_sync;
mod history_panes;
mod library_batch;
mod library_capture;
mod library_citations;
mod library_cite;
mod library_duplicates;
mod library_external_settings;
mod library_health;
mod library_import;
mod library_inbox_formats;
mod library_library_base;
mod library_roundtrip;
mod md_tables;
mod media;
mod outline;
mod panel;
mod settings;
mod sync;
mod table_formulas;
mod table_handles;
mod table_styles;
mod vault_views;
mod vim;
mod writing;

use super::*;
use platform::config;

pub(super) struct Journey {
    pub shell: Entity<Shell>,
    pub root: TempDir,
}

impl Journey {
    fn back_to_note(&self, cx: &mut gpui::VisualTestContext) {
        self.shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
        settle(cx);
    }

    pub fn text(&self, cx: &mut gpui::VisualTestContext) -> String {
        self.shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string())
    }

    pub fn typed(&self, cx: &mut gpui::VisualTestContext, text: &str, at: usize) {
        self.load(cx, &format!("{}{}", &text[..at - 1], &text[at..]), at - 1);
        cx.simulate_input(&text[at - 1..at]);
    }

    pub fn load(&self, cx: &mut gpui::VisualTestContext, text: &str, cursor: usize) {
        self.shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load(text.to_string(), cursor, cx)));
        cx.run_until_parked();
    }

    pub fn kind(&self, cx: &mut gpui::VisualTestContext, at: usize) -> Option<markdown::Kind> {
        self.shell.read_with(cx, |s, cx| s.pane().editor.read(cx).kind_at(at))
    }

    pub fn settle(&self, cx: &mut gpui::VisualTestContext) {
        super::watch(cx);
    }
}

fn chapter(failed: &mut Vec<(&'static str, String)>, name: &'static str, run: impl FnOnce()) {
    if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        let why =
            panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
        failed.push((name, why.unwrap_or_else(|| "panicked".into())));
    }
}

fn report(failed: &[(&'static str, String)]) -> Option<String> {
    let lines: Vec<String> = failed.iter().map(|(name, why)| format!("- {name}: {why}")).collect();
    (!failed.is_empty()).then(|| format!("{} chapter(s) failed:\n{}", failed.len(), lines.join("\n")))
}

#[test]
fn a_failed_chapter_does_not_hide_the_next() {
    let mut failed = Vec::new();
    let mut ran = Vec::new();
    chapter(&mut failed, "one", || panic!("formatted {}", 1));
    chapter(&mut failed, "two", || ran.push("two"));
    chapter(&mut failed, "three", || panic!("plain"));
    assert_eq!(ran, ["two"]);
    assert_eq!(report(&failed).as_deref(), Some("2 chapter(s) failed:\n- one: formatted 1\n- three: plain"));
    assert_eq!(report(&[]), None);
}

#[gpui::test]
fn end_to_end(cx: &mut TestAppContext) {
    let root = TempDir::new("e2e");
    fs::write(root.join("Courses.md"), "# Courses\n\n- math #campus\n").unwrap();
    fs::create_dir(root.join("Project")).unwrap();
    fs::write(root.join("Project/Plan.md"), "# Plan\n\n[[Courses]]\n").unwrap();
    let _config = isolated_config(&root);
    fs::create_dir_all(config::path(config::File::Config).parent().unwrap()).unwrap();
    config::save_config(&root, &[]);
    assert_eq!(config::load_config().0, Some(root.clone()));

    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), window, cx)
    });
    shell.update(cx, |s, _| s.prefs.rename = "on".into());
    cx.run_until_parked();
    let j = Journey { shell, root };
    let mut failed = Vec::new();
    chapter(&mut failed, "writing", || writing::run(&j, cx));
    chapter(&mut failed, "settings", || settings::run(&j, cx));
    chapter(&mut failed, "panel", || panel::run(&j, cx));
    chapter(&mut failed, "files", || files::run(&j, cx));
    chapter(&mut failed, "media", || media::run(&j, cx));
    let mut here = None;
    chapter(&mut failed, "vault_views", || here = Some(vault_views::run(&j, cx)));
    chapter(&mut failed, "diagrams", || diagrams::run(&j, cx));
    chapter(&mut failed, "md_tables", || md_tables::run(&j, cx));
    chapter(&mut failed, "blocks (headings)", || blocks::headings(&j, cx));
    chapter(&mut failed, "blocks (tags)", || blocks::tags(&j, cx));
    chapter(&mut failed, "blocks", || blocks::run(&j, cx));
    chapter(&mut failed, "outline", || outline::run(&j, cx));
    match &here {
        Some(here) => chapter(&mut failed, "boards", || boards::run(&j, cx, here)),
        None => failed.push(("boards", "skipped: it needs what vault_views returns".into())),
    }
    chapter(&mut failed, "cursors_comments", || cursors_comments::run(&j, cx));
    chapter(&mut failed, "dates_lists", || dates_lists::run(&j, cx));
    chapter(&mut failed, "table_handles", || table_handles::run(&j, cx));
    chapter(&mut failed, "table_styles", || table_styles::run(&j, cx));
    chapter(&mut failed, "table_formulas", || table_formulas::run(&j, cx));
    chapter(&mut failed, "embeds", || embeds::run(&j, cx));
    chapter(&mut failed, "find_mouse", || find_mouse::run(&j, cx));
    chapter(&mut failed, "csv", || csv::run(&j, cx));
    chapter(&mut failed, "bases", || bases::run(&j, cx));
    chapter(&mut failed, "library_capture", || library_capture::run(&j, cx));
    chapter(&mut failed, "library_external_settings", || library_external_settings::run(&j, cx));
    chapter(&mut failed, "library_inbox_formats", || library_inbox_formats::run(&j, cx));
    chapter(&mut failed, "library_roundtrip", || library_roundtrip::run(&j, cx));
    chapter(&mut failed, "library_cite", || library_cite::run(&j, cx));
    chapter(&mut failed, "library_citations", || library_citations::run(&j, cx));
    chapter(&mut failed, "library_import", || library_import::run(&j, cx));
    chapter(&mut failed, "library_batch", || library_batch::run(&j, cx));
    chapter(&mut failed, "library_duplicates", || library_duplicates::run(&j, cx));
    chapter(&mut failed, "library_health", || library_health::run(&j, cx));
    chapter(&mut failed, "library_library_base", || library_library_base::run(&j, cx));
    chapter(&mut failed, "history_panes", || history_panes::run(&j, cx));
    chapter(&mut failed, "git_sync", || git_sync::run(&j, cx));
    chapter(&mut failed, "sync", || sync::run(&j, cx));
    chapter(&mut failed, "vim", || vim::run(&j, cx));
    if let Some(report) = report(&failed) {
        panic!("{report}");
    }
}
