//! Document-aware local sharing. A copy never adopts a new path or saves the source.

use super::*;
use crate::views::nav::{Menu, Share};
use logic::sharing;
use platform::export;

impl Shell {
    pub(super) fn share_choices(&self, pane: usize, cx: &App) -> Vec<Share> {
        let Some(pane) = self.panes.get(pane) else { return Vec::new() };
        if !pane.page() || pane.listed() {
            return Vec::new();
        }
        // Enlarged from a note, a figure hides it: only an SVG has a file of its own to give.
        if let Some(figure) = pane.figure() {
            return figure.read(cx).file().map_or_else(Vec::new, |_| vec![Share::SvgCopy, Share::SvgSave]);
        }
        match pane.file().map(|file| &file.kind) {
            None => vec![Share::MarkdownCopy, Share::PlainCopy, Share::MarkdownSave, Share::PlainSave, Share::Pdf],
            Some(FileKind::Drawing(_)) => vec![Share::SvgCopy, Share::SvgSave, Share::Png],
            Some(FileKind::Svg(_)) => vec![Share::SvgCopy, Share::SvgSave],
            Some(FileKind::Sheet(_)) => vec![Share::TableCopy, Share::TableExport],
            Some(FileKind::Image) => vec![Share::ImageSave],
            Some(FileKind::List(_)) => Vec::new(),
        }
    }

    /// Where the export button of what the active pane shows was drawn, if that view has its own.
    fn export_button(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let pane = self.pane();
        if let Some(figure) = pane.figure() {
            return figure.read(cx).export_button();
        }
        match &pane.file()?.kind {
            FileKind::Drawing(canvas) => canvas.read(cx).export_button(),
            FileKind::Sheet(sheet) => sheet.read(cx).export_button(),
            FileKind::Svg(viewer) => viewer.read(cx).export_button(),
            FileKind::Image | FileKind::List(_) => None,
        }
    }

    pub(super) fn show_share(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A button may just have given the keys to its pane: that pane is the active one from now on.
        self.sync_after_change(window, cx);
        if self.share_choices(self.active, cx).is_empty() {
            return;
        }
        // A view with a button of its own, far from the status line: the menu opens under it, or over it at the foot
        // of the window.
        if let Some(button) = self.export_button(cx) {
            let gap = self.theme.px(4.);
            let menu = match window.viewport_size().height - button.bottom() < self.theme.px(190.) {
                true => Menu::share(point(button.left(), button.top() - gap), self.active).above(),
                false => Menu::share(point(button.left(), button.bottom() + gap), self.active),
            };
            return self.show_menu(menu.by_keys(), window, cx);
        }
        // Anchored clamps the common floating menu to the window, including narrow panes.
        let area = self.pane_box.get();
        let whole = layout::Rect { x: 0., y: 0., w: 1., h: 1. };
        let rect = if self.alone().is_some() {
            whole
        } else {
            self.layout.rects().into_iter().find(|(group, _)| *group == self.group()).map_or(whole, |(_, rect)| rect)
        };
        let right = area.left() + area.size.width * (rect.x + rect.w);
        let bottom = area.top() + area.size.height * (rect.y + rect.h);
        let at = point((right - self.theme.px(290.)).max(px(8.)), (bottom - self.theme.px(190.)).max(px(8.)));
        self.show_menu(Menu::share(at, self.active).by_keys(), window, cx);
    }

    pub(super) fn share_document(&mut self, choice: Share, window: &mut Window, cx: &mut Context<Self>) {
        match choice {
            Share::MarkdownCopy => {
                self.copy_all(false, cx);
                self.say(Tone::Done, tr("Note copied as Markdown", "Note copiée en Markdown"), cx);
                return;
            }
            Share::PlainCopy => {
                let text = sharing::plain_text(self.pane().editor.read(cx).text());
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.say(Tone::Done, tr("Note copied as plain text", "Note copiée en texte brut"), cx);
                return;
            }
            Share::Pdf => return self.export_pdf(cx),
            Share::TableCopy => return self.choose_table(Pick::CopyAs, window, cx),
            Share::TableExport => return self.choose_table(Pick::Export, window, cx),
            Share::Png => {
                if let (Some(path), Some(canvas)) = (self.pane().file_path().cloned(), self.pane().drawing().cloned()) {
                    self.export_png(path, &canvas, cx);
                }
                return;
            }
            _ => {}
        }
        let enlarged = self.pane().figure().and_then(|figure| figure.read(cx).file().map(Path::to_path_buf));
        let result: std::io::Result<(Vec<u8>, &str)> = match choice {
            Share::MarkdownSave => Ok((self.pane().editor.read(cx).text().as_bytes().to_vec(), "md")),
            Share::PlainSave => Ok((sharing::plain_text(self.pane().editor.read(cx).text()).into_bytes(), "txt")),
            Share::SvgCopy | Share::SvgSave => match self.pane().drawing() {
                _ if let Some(file) = &enlarged => fs::read(file).map(|bytes| (bytes, "svg")),
                Some(canvas) => Ok((canvas.read(cx).diagram().to_svg(diagram::COLORS[0]).into_bytes(), "svg")),
                None => self
                    .pane()
                    .file_path()
                    .ok_or_else(|| std::io::Error::other("SVG"))
                    .and_then(fs::read)
                    .map(|bytes| (bytes, "svg")),
            },
            Share::ImageSave => {
                self.pane().file_path().ok_or_else(|| std::io::Error::other("Image")).and_then(|path| {
                    fs::read(path).map(|bytes| (bytes, path.extension().and_then(|s| s.to_str()).unwrap_or("png")))
                })
            }
            _ => return,
        };
        let (bytes, extension) = match result {
            Ok(copy) => copy,
            Err(e) => {
                self.say(
                    Tone::Failed,
                    logic::lang::colon(tr("Copy unavailable", "Copie indisponible"), logic::lang::io_reason(&e)),
                    cx,
                );
                return;
            }
        };
        if matches!(choice, Share::SvgCopy) {
            cx.write_to_clipboard(ClipboardItem::new_string(String::from_utf8_lossy(&bytes).into_owned()));
            self.say(Tone::Done, tr("SVG copied", "SVG copié"), cx);
            return;
        }
        let source = enlarged.or(self.pane().displayed_path().cloned());
        let dir = source
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or(self.vault.clone())
            .unwrap_or_else(|| PathBuf::from("."));
        let stem = source.as_deref().map(vault::stem).unwrap_or_else(|| tr("Untitled", "Sans titre").to_string());
        let name = format!("{stem}{}.{extension}", tr(" copy", " copie"));
        // Bytes and suggested directory belong to this document, even if tabs change
        // while the native dialog is open. Cancellation performs no write.
        let selected = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let selected = selected.await;
            match selected {
                Ok(Ok(Some(path))) => {
                    let saved = cx
                        .background_executor()
                        .spawn(async move {
                            let path = unused(path);
                            let result = export::save(&path, &bytes);
                            (path, result)
                        })
                        .await;
                    this.update(cx, |this, cx| {
                        let (path, result) = saved;
                        match result {
                            Ok(()) => this.say(
                                Tone::Done,
                                format!(
                                    "{} {}",
                                    tr("Copy saved", "Copie enregistrée"),
                                    logic::lang::quoted(path.display())
                                ),
                                cx,
                            ),
                            Err(e) => this.say(
                                Tone::Failed,
                                logic::lang::colon(
                                    format!(
                                        "{} {}",
                                        tr("Copy not saved", "Copie non enregistrée"),
                                        logic::lang::quoted(path.display())
                                    ),
                                    logic::lang::io_reason(&e),
                                ),
                                cx,
                            ),
                        }
                    })
                    .ok();
                }
                Ok(Ok(None)) => {}
                _ => {
                    this.update(cx, |this, cx| {
                        this.say(
                            Tone::Failed,
                            tr("Could not open the save dialog", "Impossible d’ouvrir le dialogue d’enregistrement"),
                            cx,
                        )
                    })
                    .ok();
                }
            }
        })
        .detach();
    }
}

/// The path chosen, its name numbered if a file has it, as for a PDF: nothing is replaced, even when the system's window
/// asked to, and the copy the user wants is written all the same. The message says its name.
fn unused(chosen: PathBuf) -> PathBuf {
    let extension = chosen.extension().and_then(|extension| extension.to_str());
    match (chosen.parent(), extension) {
        (Some(dir), Some(extension)) if chosen.is_file() => vault::free_path(dir, &vault::stem(&chosen), extension),
        _ => chosen,
    }
}
