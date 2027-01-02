use super::*;
use std::io::Write;

impl Shell {
    pub(super) fn on_canvas_event(&mut self, canvas: Entity<Canvas>, event: &CanvasEvent, cx: &mut Context<Self>) {
        let shows = |pane: &Pane| pane.drawing() == Some(&canvas);
        if let Some(pane) = self.panes.iter().position(shows) {
            self.in_pane(pane, |this| this.canvas_event(canvas, event, cx));
            if matches!(event, CanvasEvent::Template(_)) {
                self.active = pane;
            }
        }
    }

    pub(super) fn canvas_event(&mut self, canvas: Entity<Canvas>, event: &CanvasEvent, cx: &mut Context<Self>) {
        if self.pane().file_path().is_none() || self.pane().drawing() != Some(&canvas) {
            return;
        }
        match event {
            CanvasEvent::Changed => {
                self.pane_mut().canvas_dirty = true;
                self.flush_canvas(cx);
            }
            CanvasEvent::Template(i) => self.template = Some(*i),
        }
        cx.notify();
    }

    pub(super) fn flush_canvas(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.pane().canvas_dirty {
            return true;
        }
        let (Some(path), Some(canvas)) = (self.pane().file_path().cloned(), self.pane().drawing().cloned()) else {
            return false;
        };
        let (svg, seen) = canvas.read_with(cx, |c, _| (c.diagram().to_svg(diagram::COLORS[0]), c.seen));
        let mut kept = Vec::new();
        let beside = || git::free_conflict_path(&path, &date_name(today()), "");
        let written = store::keep::write(&path, seen, beside, &mut kept, |file| file.write_all(svg.as_bytes()));
        kept.iter().for_each(|copy| self.say_kept(copy, cx));
        match written {
            Ok(seen) => {
                canvas.update(cx, |canvas, _| canvas.seen = seen);
                self.pane_mut().canvas_dirty = false;
                self.calm();
                true
            }
            Err(e) => {
                self.say(
                    Tone::Failed,
                    logic::lang::colon(
                        format!(
                            "{} {}",
                            tr("Diagram not saved", "Schéma non enregistré"),
                            logic::lang::quoted(path.display())
                        ),
                        logic::lang::io_reason(&e),
                    ),
                    cx,
                );
                false
            }
        }
    }

    pub(super) fn say_kept(&mut self, copy: &Path, cx: &mut Context<Self>) {
        let what = tr(
            "Changed here and elsewhere: the other version is in",
            "Modifié ici et ailleurs : l'autre version est dans",
        );
        self.say(Tone::Info, format!("{what} {}", copy.file_name().unwrap_or_default().to_string_lossy()), cx);
    }

    pub(super) fn export_png(&mut self, file: PathBuf, canvas: &Entity<Canvas>, cx: &mut Context<Self>) {
        let svg = canvas.read(cx).diagram().to_svg(0x1e1e1e);
        let fonts = (self.theme.sans, self.theme.mono);
        let canvas = canvas.downgrade();
        cx.spawn(async move |this, cx| {
            let drawn = cx.background_executor().spawn(async move {
                let bytes = figure::png(&svg, fonts, 2., 0xffffff).ok_or_else(|| std::io::Error::other("PNG"))?;
                let path = vault::free_path(file.parent().unwrap_or(Path::new("")), &vault::stem(&file), "png");
                platform::export::save(&path, &bytes).map(|_| path)
            });
            let saved = drawn.await;
            this.update(cx, |this, cx| {
                match saved {
                    Ok(path) => {
                        this.say(
                            Tone::Done,
                            format!("{} {}", tr("PNG exported", "PNG exporté"), logic::lang::quoted(path.display())),
                            cx,
                        );
                        this.images.push(path);
                        this.index_changed(cx);
                        canvas.update(cx, |canvas, cx| canvas.exported(cx)).ok();
                    }
                    Err(e) => this.say(
                        Tone::Failed,
                        logic::lang::colon(
                            tr("Picture not saved", "Image non enregistrée"),
                            logic::lang::io_reason(&e),
                        ),
                        cx,
                    ),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn diagram_dir(&self) -> Option<PathBuf> {
        let beside = self.pane().path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        self.nav.target_dir().or(beside).or(self.vault.clone())
    }

    pub(super) fn new_diagram(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dir) = self.diagram_dir().filter(|_| self.vault.is_some()) {
            self.add_diagram(&dir, tr("Diagram", "Schéma"), Diagram::blank(), window, cx);
        }
    }

    pub(super) fn new_diagram_from(&mut self, template: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(template) = logic::library::templates().into_iter().nth(template) else { return };
        if let Some(dir) = self.diagram_dir().filter(|_| self.vault.is_some()) {
            self.add_diagram(&dir, template.name, (template.make)(), window, cx);
        }
    }

    pub(super) fn import_diagram(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Import", "Importer").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(file) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| this.import_file(&file, window, cx)).ok();
            }
        })
        .detach();
    }

    pub(super) fn import_file(&mut self, file: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let drawio = file.extension().is_some_and(|e| e == "drawio" || e == "xml");
        let read = fs::read_to_string(file).map_err(|e| logic::lang::io_reason(&e)).and_then(|text| match drawio {
            true => import::drawio(&text),
            false => import::excalidraw(&text),
        });
        match (read, self.diagram_dir()) {
            (Ok(imported), Some(dir)) => {
                self.add_diagram(&dir, &vault::stem(file), imported.diagram, window, cx);
                if imported.skipped > 0 {
                    let said = if imported.skipped == 1 {
                        tr("item not imported", "élément non importé")
                    } else {
                        tr("items not imported", "éléments non importés")
                    };
                    self.say(Tone::Info, format!("{} {said}", imported.skipped), cx);
                }
            }
            (Err(e), _) => self.say(Tone::Failed, logic::lang::colon(tr("Import failed", "Import impossible"), e), cx),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn show_figure(&mut self, source: viewer::Source, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        let figure = cx.new(|cx| viewer::Viewer::new(source, theme, cx));
        cx.subscribe_in(&figure, window, |this, figure, event, window, cx| match event {
            viewer::ViewerEvent::ToCanvas(text) => {
                if let Some(pane) = this.panes.iter().position(|pane| pane.figure() == Some(figure)) {
                    this.active = pane;
                }
                this.mermaid_to_canvas(text, window, cx)
            }
        })
        .detach();
        window.focus(&figure.focus_handle(cx), cx);
        self.pane_mut().set_cover(Cover::Figure(figure));
        cx.notify();
    }

    pub(super) fn mermaid_to_canvas(&mut self, source: &str, window: &mut Window, cx: &mut Context<Self>) {
        let beside = self.pane().path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let dir = beside.or_else(|| self.diagram_dir()).filter(|_| self.vault.is_some());
        let (Some(made), Some(dir)) = (logic::mermaid::to_diagram(source), dir) else {
            return;
        };
        let name = self.pane().path.as_deref().map(vault::stem).unwrap_or_default();
        let name = if name.is_empty() {
            tr("Diagram", "Schéma").to_string()
        } else {
            format!("{name} - {}", tr("diagram", "schéma"))
        };
        self.pane_mut().clear_figure();
        self.add_diagram(&dir, &name, made.diagram, window, cx);
        if made.skipped > 0 {
            let lines = format!(
                "{} {}",
                made.skipped,
                if made.skipped == 1 {
                    tr("line was not understood", "ligne n'a pas été comprise")
                } else {
                    tr("lines were not understood", "lignes n'ont pas été comprises")
                }
            );
            self.say(Tone::Info, lines, cx);
        }
    }

    pub(super) fn add_diagram(
        &mut self,
        dir: &Path,
        name: &str,
        diagram: Diagram,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = vault::free_path(dir, name, "svg");
        if let Err(e) = vault::write(&path, diagram.to_svg(diagram::COLORS[0])) {
            return self.say(
                Tone::Failed,
                logic::lang::colon(tr("Diagram not saved", "Schéma non enregistré"), logic::lang::io_reason(&e)),
                cx,
            );
        }
        self.show_new_file(path, window, cx);
    }

    pub(super) fn show_new_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.images.contains(&path) {
            self.images.push(path.clone());
            self.indexing.shown.names += 1;
        }
        self.index_changed(cx);
        self.nav.reveal(&path);
        if self.pane().settings() || self.pane().tool().is_some() {
            self.add_tab(window, cx);
        }
        self.load_note(&path, cx);
        self.nav.give_note_room();
        if let Some(canvas) = self.pane().drawing() {
            window.focus(&canvas.focus_handle(cx), cx);
        } else if let Some(list) = self.pane().list_view() {
            window.focus(&list.focus_handle(cx), cx);
        } else if let Some(viewer) = self.pane().viewer() {
            window.focus(&viewer.focus_handle(cx), cx);
        }
        self.settle_nav(window, cx);
    }
}
