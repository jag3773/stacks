use super::*;

impl Editor {
    pub(super) fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        if let Some(text) = self.pick_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            if cut {
                self.clear_pick(cx);
            }
            return;
        }
        if !self.more.is_empty() {
            let mut sels: Vec<_> = self.more.iter().map(|(sel, _)| sel.clone()).chain([self.sel.clone()]).collect();
            sels.retain(|sel| !sel.is_empty());
            sels.sort_by_key(|sel| sel.start);
            if !sels.is_empty() {
                let texts: Vec<&str> = sels.into_iter().map(|sel| &self.content[sel]).collect();
                cx.write_to_clipboard(ClipboardItem::new_string(texts.join("\n")));
            }
            if cut {
                self.push_undo(true);
                self.held = true;
                self.each(cx, |this, cx| {
                    if !this.sel.is_empty() {
                        this.edit(this.sel.clone(), "", cx);
                    }
                });
            }
            return;
        }
        if self.sel.is_empty() {
            return;
        }
        let text = self.cells_text().unwrap_or_else(|| self.content[self.sel.clone()].to_string());
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if cut && !self.clear_cells(cx) {
            self.edit(self.sel.clone(), "", cx);
            self.realign(cx);
        }
    }

    pub(super) fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let files = item.entries().iter().find_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            _ => None,
        });
        if let Some(files) = files.filter(|files| !files.is_empty() && !self.dirs.is_empty()) {
            if !self.held {
                let line = self.line_range(self.cursor());
                let empty = self.content[line.clone()].trim().is_empty();
                let at = if empty { line.start } else { (line.end + 1).min(self.content.len()) };
                cx.emit(EditorEvent::PasteFiles(files, self.clear_of_blocks(at)));
            }
            return;
        }
        let image = item.entries().iter().find_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some((image, extension(image.format)?)),
            _ => None,
        });
        let text = match (image, self.dirs.first()) {
            (Some((image, extension)), Some(_)) => match self.file_picture(extension, &image.bytes) {
                Ok(link) => link,
                Err(e) => {
                    cx.emit(EditorEvent::Failed(logic::lang::colon(
                        tr("Picture not pasted", "Image non collée"),
                        logic::lang::io_reason(&e),
                    )));
                    return;
                }
            },
            _ => match item.text() {
                Some(text) => text.replace("\r\n", "\n"),
                None => return,
            },
        };
        if self.paste_in_table(&text, cx) {
            return;
        }
        let line = self.line_range(self.sel.start);
        let (sel, table) = (self.sel.clone(), md::paste_table(&text).filter(|_| !self.in_code(line.start)));
        if let Some(table) = table {
            let (from, lead, tail) = self.table_room(&sel);
            self.push_undo(true);
            return self.edit(from..sel.end, &format!("{lead}{table}{tail}"), cx);
        }
        self.push_undo(true);
        if !sel.is_empty() && md::is_url(text.trim()) && self.linkable() {
            let part = self.past_marker();
            let linked = format!("[{}]({})", &self.content[part.clone()], text.trim());
            return self.edit(part, &linked, cx);
        }
        self.edit(sel, &text, cx);
        self.realign(cx);
    }

    pub(super) fn table_room(&self, sel: &Range<usize>) -> (usize, &'static str, &'static str) {
        let line = self.line_range(sel.start);
        let alone = self.content[line.start..sel.start].trim().is_empty();
        let apart = line.start == 0 || self.content[..line.start].ends_with("\n\n");
        let lead = match (alone, apart) {
            (true, true) => "",
            (true, false) => "\n",
            (false, _) => "\n\n",
        };
        let rest = self.line_range(sel.end);
        let next = self.content[rest.end..].strip_prefix('\n').and_then(|n| n.lines().next());
        let tail = if !self.content[sel.end..rest.end].trim().is_empty() {
            "\n\n"
        } else if next.is_some_and(|n| !n.trim().is_empty()) {
            "\n"
        } else {
            ""
        };
        (if alone { line.start } else { sel.start }, lead, tail)
    }
}

fn extension(format: ImageFormat) -> Option<&'static str> {
    Some(match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Svg => "svg",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tiff",
        ImageFormat::Ico | ImageFormat::Pnm => return None,
    })
}
