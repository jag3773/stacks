use super::*;

impl Editor {
    pub fn part_to_split(&self) -> Option<Range<usize>> {
        let body = md::front_matter(&self.content);
        let (from, to) =
            if self.sel.is_empty() { (self.position(), self.content.len()) } else { (self.sel.start, self.sel.end) };
        self.trimmed(from.max(body), to.max(body))
    }

    pub fn replace_part(&mut self, part: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.sel = part;
        self.insert_filled(text, text.len(), cx);
    }

    #[cfg(test)]
    pub fn select_part(&mut self, part: Range<usize>, cx: &mut Context<Self>) {
        self.sel = part;
        cx.notify();
    }
}
